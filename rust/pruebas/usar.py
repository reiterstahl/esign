"""Usa la ventana de Linux como una persona, con una tarjeta y un GAUDI de mentira, y revisa lo que quedó firmado."""

from io import BytesIO
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from time import monotonic, sleep, time

from PIL import Image
import pypdfium2_raw

import comun
from comun import BASE, MODULO, PIN, T, caso, modo, pdf_de_prueba, raiz, terminar

FOTOS = Path("/salida/ventana")
FOTOS.mkdir(exist_ok=True)
PANTALLA = f":{20 + os.getpid() % 50}"
CASA, PROGRAMA = T / "casa", T / "programa"
PROGRAMA.mkdir()
shutil.copy("/salida/debug/esign", PROGRAMA)
shutil.copy(next(Path(pypdfium2_raw.__file__).parent.glob("libpdfium.*")), PROGRAMA / "libpdfium.so")
ENTORNO = {**os.environ, "DISPLAY": PANTALLA, "XDG_DATA_HOME": str(CASA), "ESIGN_PRUEBA_MODULO": MODULO,
           "ESIGN_PRUEBA_TSA": f"{BASE}/tsa", "ESIGN_PRUEBA_RAIZ": str(T / "raiz.pem")}
ENTORNO.pop("WAYLAND_DISPLAY", None)
subprocess.Popen(["Xvfb", PANTALLA, "-screen", "0", "1280x860x24"], stderr=subprocess.DEVNULL)
sleep(1)


def x(*orden):
    r = subprocess.run(["xdotool", *map(str, orden)], env=ENTORNO, capture_output=True, text=True)
    return r.stdout.strip()


def esperar(que, condicion, limite=20):
    fin = monotonic() + limite
    while monotonic() < fin:
        if r := condicion():
            return r
        sleep(0.05)
    foto(f"fallo-{sys.argv[1]}")
    raise AssertionError(f"no llegó: {que}")


def foto(nombre):
    subprocess.run(["import", "-window", "root", FOTOS / f"usar-{nombre}.png"], env=ENTORNO, capture_output=True)
    # La captura le quita el teclado a la ventana.
    if ventana := x("search", "--name", "^eSign"):
        x("windowfocus", ventana)


def clic(donde, espera=0.35):
    x("mousemove", *donde, "click", 1)
    sleep(espera)


def escribir(texto):
    x("type", "--delay", 12, texto)
    sleep(0.15)


def tecla(*cuales):
    x("key", *cuales)
    sleep(0.15)


# Dónde está cada cosa con la ventana en su tamaño inicial.
CONTINUAR, GAUDI, YA_ME_CONECTE, GUARDAR_POSICION = (1111, 781), (1186, 588), (690, 473), (1111, 727)
ABAJO, OFFICE = (1111, 803), (979, 30)


class Ventana:
    def __init__(self, *archivos, **entorno):
        self.errores = (T / "errores.txt").open("w+")
        self.p = subprocess.Popen([PROGRAMA / "esign", *archivos], env={**ENTORNO, **entorno}, stderr=self.errores)
        self.id = esperar("la ventana", lambda: x("search", "--name", "^eSign"))
        x("windowmove", self.id, 0, 0, "windowfocus", self.id)
        sleep(1.5)

    def __enter__(self):
        return self

    def __exit__(self, tipo, *_):
        if tipo:
            foto(f"fallo-{sys.argv[1]}")
        self.p.kill()
        self.p.wait()
        self.errores.seek(0)
        # En el contenedor no hay un escritorio que avise los cambios de tema.
        dicho = "".join(l for l in self.errores if l.strip() and "xdg desktop settings" not in l)
        assert tipo or not dicho, dicho


def documento(nombre):
    carpeta = T / "documentos"
    shutil.rmtree(CASA, ignore_errors=True)
    carpeta.mkdir(exist_ok=True)
    for viejo in carpeta.glob(f"{Path(nombre).stem}*"):
        viejo.unlink()
    (carpeta / nombre).write_bytes(pdf_de_prueba(con_hueco=False))
    return carpeta / nombre


def firmado(origen, sufijo="-firmado"):
    destino = origen.with_name(f"{origen.stem}{sufijo}{origen.suffix}")
    return esperar(f"{destino.name}", lambda: destino.exists() and destino.read_bytes())


def con_identidad():
    (CASA / "eSign").mkdir(parents=True, exist_ok=True)
    (CASA / "eSign" / "identidad.json").write_text(json.dumps(
        {"nombre": "Andrea Muñoz Vega", "identificacion": "1-0123-0456", "tipo": "Cédula"}))


def copia_para_gaudi(extension, vistas=()):
    def nueva():
        return next((c for c in (CASA / "eSign" / "GAUDI").rglob(f"*{extension}") if c not in vistas and c.stat().st_size), None)
    return esperar("la copia para GAUDI", nueva)


# --- Tarjeta ---

def con_tarjeta():
    from firma import comprobar, pdf_valido

    def una():
        origen = documento("contrato.pdf")
        with Ventana(origen):
            foto("tarjeta-aviso")
            clic(CONTINUAR, 1.5)
            foto("tarjeta-pin")
            escribir("999999")
            tecla("Return")
            sleep(1.5)
            foto("tarjeta-pin-mal")
            assert not list(origen.parent.glob("contrato-*")), "guardó algo con el PIN mal"
            escribir(PIN)
            tecla("Return")
            pdf = firmado(origen)
            sleep(1.5)
            foto("tarjeta-lista")
        comprobar(origen.read_bytes(), pdf, ("--x", "28", "--y", "668"))

    def lote():
        origenes = [documento(f"{n}.pdf") for n in ("uno", "dos", "tres")]
        with Ventana(*origenes):
            for _ in origenes:
                clic(GUARDAR_POSICION, 1)
            foto("lote-listo-para-firmar")
            clic(CONTINUAR, 1.5)
            escribir(PIN)
            tecla("Return")
            pdfs = [firmado(o) for o in origenes]
            sleep(1)
            foto("lote-firmado")
        for pdf in pdfs:
            pdf_valido(pdf)

    def revocada():
        origen = documento("revocado.pdf")
        modo.add("revocado")
        comun.pedidos.clear()
        try:
            with Ventana(origen):
                clic(CONTINUAR, 1.5)
                escribir(PIN)
                tecla("Return")
                sleep(2.5)
                foto("tarjeta-revocada")
                assert "/ocsp" in comun.pedidos, "ni siquiera llegó a comprobar la revocación"
        finally:
            modo.clear()
        assert not list(origen.parent.glob("revocado-*")), "firmó con un certificado revocado"

    caso("firma con la tarjeta, después de un PIN incorrecto", una)
    caso("firma un lote de tres", lote)
    caso("no firma con un certificado revocado", revocada)


# --- GAUDI ---

def con_gaudi():
    import gaudi

    def flujo(autor, revisar):
        def probar():
            origen = documento("carta.pdf")
            with Ventana(origen):
                clic(GAUDI, 0.8)
                foto("gaudi-conectar")
                clic(YA_ME_CONECTE, 0.6)
                clic(CONTINUAR, 1)
                tecla("ctrl+a")
                escribir("Andrea Muñoz Vega")
                tecla("Tab")
                tecla("Tab")
                tecla("ctrl+a")
                escribir("101230456")
                sleep(0.5)
                foto("gaudi-datos")
                clic(ABAJO, 1.5)
                copia = copia_para_gaudi(".pdf")
                foto("gaudi-esperando")
                respuesta = gaudi.sellar(gaudi.con_evidencia(gaudi.firmar(copia.read_bytes(), autor), gaudi.evidencia(autor)))
                copia.write_bytes(respuesta)
                revisar(origen, copia, respuesta)
        return probar

    def buena(origen, copia, respuesta):
        assert firmado(origen, "-firmado-gaudi") == respuesta
        sleep(1.5)
        foto("gaudi-lista")
        assert not copia.exists(), "quedó la copia"
        guardada = json.loads((CASA / "eSign" / "identidad.json").read_text())
        assert guardada["identificacion"] == "1-0123-0456", guardada

    def ajena(origen, copia, _):
        sleep(4.5)
        foto("gaudi-ajena")
        assert not list(origen.parent.glob("carta-*")), "guardó la firma de otra persona"
        assert copia.exists()

    caso("firma con GAUDI y guarda la identidad", flujo(gaudi.movil, buena))
    caso("no guarda la firma de otra persona", flujo(gaudi.ajeno, ajena))


# --- Office ---

def con_office():
    import office

    def excel():
        pdf = documento("nota.pdf")
        con_identidad()
        origen = pdf.with_name("planilla.xlsx")
        for viejo in pdf.parent.glob("planilla*"):
            viejo.unlink()
        Image.new("RGB", (30, 20), "teal").save(T / "f.png")
        assert office.poi("crear", T, T / "f.png") == "ok"
        shutil.copyfile(T / "x.xlsx", origen)
        with Ventana(pdf, ESIGN_PRUEBA_ELEGIDO=str(origen)):
            clic(OFFICE, 1)
            foto("office-elegido")
            clic((640, 555), 1.5)
            copia = copia_para_gaudi(".xlsx")
            foto("office-esperando")
            respuesta = office.firmar(copia).read_bytes()
            copia.write_bytes(respuesta)
            assert firmado(origen) == respuesta
            sleep(1)
            foto("office-lista")
            assert not copia.exists(), "quedó la copia"

    caso("firma un Excel", excel)
    office.java.stdin.close()


# --- Acerca de eSign ---

def con_acerca():
    ACERCA, AUTOMATICAS, BOTON = (1056, 30), (600, 448), (560, 531)
    preferencia = CASA / "eSign" / "actualizaciones.json"

    def descargar():
        with Ventana(documento("nota.pdf"), ESIGN_PRUEBA_ACTUALIZACION="disponible") as v:
            clic(ACERCA, 0.8)
            foto("acerca-disponible")
            clic(AUTOMATICAS)
            assert json.loads(preferencia.read_text()) == {"automaticas": False}, "no guardó la preferencia"
            clic(BOTON, 0.9)
            foto("acerca-descargando")
            sleep(2.5)
            foto("acerca-lista")
            clic(BOTON)
            assert v.p.wait(5) == 0, "no se cerró para instalar"

    def otros(estado):
        with Ventana(documento("nota.pdf"), **({"ESIGN_PRUEBA_ACTUALIZACION": estado} if estado else {})):
            clic(ACERCA, 0.8)
            foto(f"acerca-{estado or 'portatil'}")
            tecla("Escape")

    caso("descarga una versión nueva y se cierra para instalarla", descargar)
    caso("al día", lambda: otros("al_dia"))
    caso("error", lambda: otros("error"))
    caso("portátil", lambda: otros(None))


# --- Lo último que firmaste ---

def con_inicio():
    ARCHIVO = CASA / "eSign" / "recientes.json"
    abiertos = T / "abiertos.txt"
    (T / "bin").mkdir()
    (T / "bin" / "xdg-open").write_text(f'#!/bin/sh\necho "$1" >> {abiertos}\n')
    (T / "bin" / "xdg-open").chmod(0o755)
    con_visor = {"PATH": f"{T / 'bin'}:{os.environ['PATH']}"}

    def preparar(cuantos):
        origen = documento("Contrato de alquiler-firmado.pdf")
        ahora = int(time())
        nombres = [origen.name, "Informe de avance de diciembre con un nombre larguísimo que no entra en la fila-firmado.pdf",
                   "Planilla de tiempos-firmado.xlsx"] + [f"Anexo {i}-firmado.pdf" for i in range(4, 40)]
        lista = [{"ruta": str(origen.with_name(n)), "cuando": ahora - i * 40_000, "metodo": "gaudi" if i % 3 else "tarjeta"}
                 for i, n in enumerate(nombres[:cuantos])]
        ARCHIVO.parent.mkdir(parents=True, exist_ok=True)
        ARCHIVO.write_text(json.dumps({"guardar": True, "documentos": lista}))
        abiertos.write_text("")
        return origen

    def vacio():
        documento("nota.pdf")
        for tema in ("claro", "oscuro"):
            (CASA / "eSign").mkdir(parents=True, exist_ok=True)
            (CASA / "eSign" / "preferencias.json").write_text(json.dumps({"tema": tema}))
            with Ventana():
                foto(f"inicio-vacio-{tema}")

    def lista():
        origen = preparar(30)
        for tema in ("oscuro", "claro"):
            (CASA / "eSign" / "preferencias.json").write_text(json.dumps({"tema": tema}))
            with Ventana(**con_visor) as v:
                foto(f"inicio-lista-{tema}")
                x("windowsize", v.id, 820, 620)
                sleep(0.6)
                foto(f"inicio-chica-{tema}")
                x("windowsize", v.id, 1280, 860)
                sleep(0.6)
                clic((700, 196), 0.8)
                esperar("abrir el primero", lambda: abiertos.read_text().strip() == str(origen))
                abiertos.write_text("")
                clic((700, 264), 0.8)
                foto(f"inicio-no-esta-{tema}")
                assert not abiertos.read_text(), "abrió uno que ya no está"
                for _ in range(24):
                    tecla("Tab")
                foto(f"inicio-teclado-{tema}")

    def anotado():
        origen = documento("contrato.pdf")
        with Ventana(origen):
            clic(CONTINUAR, 1.5)
            escribir(PIN)
            tecla("Return")
            firmado(origen)
            uno, = esperar("la anotación", lambda: ARCHIVO.exists() and json.loads(ARCHIVO.read_text())["documentos"])
            assert uno["metodo"] == "tarjeta" and uno["ruta"].endswith("contrato-firmado.pdf"), uno

    caso("pantalla vacía", vacio)
    caso("abre los recientes y avisa si uno ya no está", lista)
    caso("anota lo que se firma", anotado)


{"inicio": con_inicio, "tarjeta": con_tarjeta, "gaudi": con_gaudi, "office": con_office, "acerca": con_acerca}[sys.argv[1]]()
terminar()
