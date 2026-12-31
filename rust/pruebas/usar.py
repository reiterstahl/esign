"""Usa la ventana como una persona, en Linux o en una Mac, con una tarjeta y un GAUDI de mentira, y revisa lo que quedó firmado."""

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
from comun import BASE, COMPILADO, MODULO, PIN, T, caso, modo, pdf_de_prueba, raiz, terminar

MAC = sys.platform == "darwin"
if MAC:
    import manos_mac
    # La ventana, su barra de título, la barra de menús y el Dock.
    manos_mac.agrandar(1280, 1020)
FOTOS = COMPILADO / "ventana"
FOTOS.mkdir(exist_ok=True)
PANTALLA = f":{20 + os.getpid() % 50}"
CASA, PROGRAMA = T / "casa", T / "programa"
PROGRAMA.mkdir()
shutil.copy(COMPILADO / "debug" / "esign", PROGRAMA)
shutil.copy(next(Path(pypdfium2_raw.__file__).parent.glob("libpdfium.*")), PROGRAMA)
# Dónde guarda eSign sus datos y las copias para GAUDI.
DATOS = CASA / "Library" / "Application Support" / "eSign" if MAC else CASA / "eSign"
PARA_GAUDI = CASA / "eSign" / "GAUDI"
ENTORNO = {**os.environ, "DISPLAY": PANTALLA, "HOME" if MAC else "XDG_DATA_HOME": str(CASA), "ESIGN_PRUEBA_MODULO": MODULO,
           "ESIGN_PRUEBA_TSA": f"{BASE}/tsa", "ESIGN_PRUEBA_RAIZ": str(T / "raiz.pem")}
ENTORNO.pop("WAYLAND_DISPLAY", None)
if not MAC:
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
    foto("fallo-" + "-".join(sys.argv[1:]))
    raise AssertionError(f"no llegó: {que}")


def enfocar(ventana):
    # Sin un escritorio que reparta el foco, el primer pedido se puede perder si la ventana recién aparece.
    def tiene():
        x("windowfocus", ventana)
        sleep(0.05)
        return x("getwindowfocus") == ventana
    fin = monotonic() + 10
    while not tiene():
        assert monotonic() < fin, "la ventana no recibe el teclado"


def foto(nombre):
    if MAC:
        return manos_mac.foto(FOTOS / f"usar-{nombre}.png")
    subprocess.run(["import", "-window", "root", FOTOS / f"usar-{nombre}.png"], env=ENTORNO, capture_output=True)
    # La captura le quita el teclado a la ventana.
    if ventana := x("search", "--name", "^eSign"):
        enfocar(ventana)


def clic(donde, espera=0.35):
    if MAC:
        manos_mac.clic(Ventana.origen[0] + donde[0], Ventana.origen[1] + donde[1])
    else:
        x("mousemove", *donde, "click", 1)
    sleep(espera)


def arrastrar(desde, hasta):
    if MAC:
        manos_mac.arrastrar(*([o + v for o, v in zip(Ventana.origen, p)] for p in (desde, hasta)))
    else:
        x("mousemove", *desde, "mousedown", 1)
        for n in range(1, 13):
            x("mousemove", *(round(a + (b - a) * n / 12) for a, b in zip(desde, hasta)))
        x("mouseup", 1)
    sleep(0.4)


def escribir(texto):
    manos_mac.escribir(texto) if MAC else x("type", "--delay", 12, texto)
    sleep(0.15)


def tecla(*cuales):
    for cual in cuales:
        manos_mac.tecla(cual) if MAC else x("key", cual)
    sleep(0.15)


# Dónde está cada cosa con la ventana en su tamaño inicial.
CONTINUAR, GAUDI, YA_ME_CONECTE, GUARDAR_POSICION = (1111, 781), (1186, 588), (690, 473), (1111, 727)
TARJETA = (1036, 588)
ABAJO, OFFICE = (1111, 803), (979, 30)


class Ventana:
    origen = (0, 0)

    def __init__(self, *archivos, **entorno):
        self.errores = (T / "errores.txt").open("w+")
        self.p = subprocess.Popen([PROGRAMA / "esign", *archivos], env={**ENTORNO, **entorno}, stderr=self.errores)
        try:
            self.id = esperar("la ventana", lambda: manos_mac.ventana(self.p.pid) if MAC else x("search", "--name", "^eSign"))
        except AssertionError as e:
            estado = self.p.poll()
            hilos = [] if MAC or estado is not None else [h.joinpath("wchan").read_text() for h in Path(f"/proc/{self.p.pid}/task").glob("*")]
            self.p.kill()
            self.errores.seek(0)
            raise AssertionError(f"{e}; salida {estado}, hilos {hilos}, dijo: {self.errores.read()[-600:]}") from None
        if MAC:
            sleep(1.5)
            cuadro = manos_mac.ventana(self.p.pid)
            # Las coordenadas de acá abajo son del contenido, que mide 1280 × 860: el resto es la barra de título.
            Ventana.origen = (cuadro[0], cuadro[1] + cuadro[3] - 860)
            assert cuadro[2] == 1280 and cuadro[3] >= 860, f"la ventana es {cuadro} en una pantalla de {manos_mac.pantalla()}"
            return
        x("windowmove", self.id, 0, 0)
        enfocar(self.id)
        sleep(1.5)

    def __enter__(self):
        return self

    def __exit__(self, tipo, *_):
        if tipo:
            foto("fallo-" + "-".join(sys.argv[1:]))
        salida = self.p.poll()
        if salida is not None and salida < 0:
            print(f"  eSign se cayó con la señal {-salida}:", manos_mac.informe_de_fallo(self.p.pid) if MAC else "", flush=True)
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
    if MAC:
        # Como quien ya leyó la explicación de la red local.
        DATOS.mkdir(parents=True)
        (DATOS / "avisos.json").write_text('{"redLocal": true}')
        subprocess.run(["osascript", "-e", 'tell application "Finder" to close every window'], capture_output=True)
    (carpeta / nombre).write_bytes(pdf_de_prueba(con_hueco=False))
    return carpeta / nombre


def firmado(origen, sufijo="-firmado"):
    destino = origen.with_name(f"{origen.stem}{sufijo}{origen.suffix}")
    return esperar(f"{destino.name}", lambda: destino.exists() and destino.read_bytes())


def con_identidad():
    DATOS.mkdir(parents=True, exist_ok=True)
    (DATOS / "identidad.json").write_text(json.dumps(
        {"nombre": "Andrea Muñoz Vega", "identificacion": "1-0123-0456", "tipo": "Cédula"}))


def copia_para_gaudi(extension, vistas=()):
    def nueva():
        return next((c for c in PARA_GAUDI.rglob(f"*{extension}") if c not in vistas and c.stat().st_size), None)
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
                esperar("la comprobación de revocación", lambda: "/ocsp" in comun.pedidos)
                sleep(2.5)
                foto("tarjeta-revocada")
        finally:
            modo.clear()
        assert not list(origen.parent.glob("revocado-*")), "firmó con un certificado revocado"

    caso("firma con la tarjeta, después de un PIN incorrecto", una)
    caso("firma un lote de tres", lote)
    caso("no firma con un certificado revocado", revocada)


# --- PDF con contraseña ---

def con_clave():
    from firma import cifrar, comprobar
    # El diálogo está centrado: el campo tiene el teclado desde que aparece.
    CONTRATO = ("--x", "28", "--y", "668")

    def protegido(nombre, *como):
        origen = documento(nombre)
        origen.write_bytes(cifrar(origen.read_bytes(), "256", *como))
        return origen

    def firmar_con(origen, clave):
        clic(CONTINUAR, 1.5)
        escribir(PIN)
        tecla("Return")
        pdf = firmado(origen)
        sleep(1.5)
        foto(f"clave-lista-{origen.stem}")
        comprobar(origen.read_bytes(), pdf, CONTRATO, clave=clave)

    def una():
        origen = protegido("contrato.pdf")
        with Ventana(origen):
            foto("clave-pide")
            escribir("otra")
            tecla("Return")
            sleep(1)
            foto("clave-mal")
            escribir("abre")
            tecla("Return")
            sleep(1.5)
            foto("clave-abierto")
            firmar_con(origen, "abre")
        guardado = "".join(f.read_text(errors="replace") for f in DATOS.rglob("*") if f.is_file())
        assert "abre" not in guardado.replace("abrev", ""), "guardó la contraseña"

    def de_permisos():
        origen = protegido("contrato.pdf", "", "permisos", "--modify=none")
        with Ventana(origen):
            foto("clave-permisos")
            escribir("permisos")
            tecla("Return")
            sleep(1.5)
            firmar_con(origen, "permisos")

    def sin_escribirla():
        """Cifrado, pero se abre y se firma sin contraseña."""
        origen = protegido("contrato.pdf", "", "permisos")
        with Ventana(origen):
            firmar_con(origen, "")

    def cancelar():
        with Ventana(protegido("contrato.pdf")):
            escribir("ab")
            tecla("Escape")
            sleep(0.8)
            foto("clave-cancelada")

    def lote():
        origenes = [documento("uno.pdf"), protegido("dos.pdf"), documento("tres.pdf")]
        with Ventana(*origenes):
            clic(GUARDAR_POSICION, 1)
            foto("clave-lote")
            escribir("abre")
            tecla("Return")
            sleep(1.2)
            clic(GUARDAR_POSICION, 1)
            clic(GUARDAR_POSICION, 1)
            clic(CONTINUAR, 1.5)
            escribir(PIN)
            tecla("Return")
            for origen, clave in zip(origenes, (None, "abre", None)):
                comprobar(origen.read_bytes(), firmado(origen), CONTRATO, clave=clave)

    def por_gaudi():
        origen = protegido("contrato.pdf")
        with Ventana(origen):
            escribir("abre")
            tecla("Return")
            sleep(1.5)
            clic(GAUDI, 0.8)
            clic(YA_ME_CONECTE, 0.6)
            clic(CONTINUAR, 1)
            foto("clave-gaudi")
            assert not list(PARA_GAUDI.rglob("*.pdf")), "le entregó a GAUDI un PDF con contraseña"
            clic(TARJETA, 0.8)
            firmar_con(origen, "abre")

    caso("pide la contraseña, avisa si está mal y firma", una)
    caso("pide la de permisos si no se puede firmar", de_permisos)
    caso("cifrado, sin contraseña para abrirlo", sin_escribirla)
    caso("cancela sin abrirlo", cancelar)
    caso("uno con contraseña en un lote", lote)
    caso("con GAUDI manda a la tarjeta", por_gaudi)


# --- GAUDI ---

def con_gaudi():
    de_la_tarjeta = comun.persona
    import gaudi  # Cambia por quién responde el servidor.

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
                if MAC:
                    assert copia.parent.stat().st_mode & 0o777 == 0o700
                    assert copia.stat().st_mode & 0o777 == 0o600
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
        if MAC:
            for ruta in (DATOS / "identidad.json", DATOS / "recientes.json"):
                assert ruta.stat().st_mode & 0o777 == 0o600, ruta
            firmada = origen.with_name("carta-firmado-gaudi.pdf")
            assert firmada.stat().st_mode & 0o666 == origen.stat().st_mode & 0o666, "el firmado no sigue al original"
        guardada = json.loads((DATOS / "identidad.json").read_text())
        assert guardada["identificacion"] == "1-0123-0456", guardada

    def ajena(origen, copia, _):
        sleep(4.5)
        foto("gaudi-ajena")
        assert not list(origen.parent.glob("carta-*")), "guardó la firma de otra persona"
        assert copia.exists()

    def ya_firmado():
        otra = gaudi.evidencia(gaudi.ajeno)
        primera = gaudi.sellar(gaudi.con_evidencia(gaudi.firmar(pdf_de_prueba(con_hueco=False), gaudi.ajeno, visible=True), otra))
        origen = documento("carta.pdf")
        origen.write_bytes(primera)
        con_identidad()
        with Ventana(origen):
            foto("gaudi-ya-firmado-tarjeta")
            clic(GAUDI, 0.8)
            clic(YA_ME_CONECTE, 0.6)
            foto("gaudi-ya-firmado")
            clic(CONTINUAR, 1)
            foto("gaudi-ya-firmado-datos")
            clic(ABAJO, 1.5)
            copia = copia_para_gaudi(".pdf")
            assert copia.read_bytes() == primera, "cambió el PDF que ya estaba firmado"
            respuesta = gaudi.sellar(gaudi.con_evidencia(
                gaudi.firmar(primera, gaudi.movil, nombre="Firma2"), gaudi.evidencia(gaudi.movil)), campo="Sello2")
            copia.write_bytes(respuesta)
            assert firmado(origen, "-firmado-gaudi") == respuesta
            sleep(1.5)
            foto("gaudi-ya-firmado-lista")

    caso("firma con GAUDI y guarda la identidad", flujo(gaudi.movil, buena))
    caso("no guarda la firma de otra persona", flujo(gaudi.ajeno, ajena))
    caso("agrega la firma a un PDF que ya tiene una", ya_firmado)
    comun.persona = de_la_tarjeta


# --- Un aviso en varios lugares ---

def con_repetidos():
    from firma import comprobar, pdf_valido

    # Con una página tamaño carta: el aviso empieza en (28, 668) y la barra va encima.
    REPETIR, QUITAR, AVISO, ZOOM = (345, 684), (482, 684), (390, 765), (800 - 46) / 792
    # En qué página, dentro del menú que se abre sobre la barra.
    PAGINA = {1: (312, 581), 2: (406, 581), 3: (500, 581)}
    TRES = comun.girado(0)

    def firmar_abierto(origen):
        clic(CONTINUAR, 1.5)
        escribir(PIN)
        tecla("Return")
        pdf = firmado(origen)
        sleep(1.5)
        return pdf

    def abrir(contenido):
        origen = documento("contrato.pdf")
        origen.write_bytes(contenido)
        return origen

    def otra_pagina():
        origen = abrir(TRES)
        with Ventana(origen):
            foto("repetir-uno")
            clic(REPETIR, 0.8)
            foto("repetir-menu")
            clic(PAGINA[3], 1)
            foto("repetir-dos")
            arrastrar(AVISO, (AVISO[0] + 100, AVISO[1] - 300))
            foto("repetir-movido")
            pdf = firmar_abierto(origen)
            foto("repetir-firmado")
        comprobar(TRES, pdf, ("--x", "28", "--y", "668", "--repetir", f"3,{28 + 100 / ZOOM},{668 - 300 / ZOOM}"))

    def misma_pagina():
        origen = documento("contrato.pdf")
        with Ventana(origen):
            clic(REPETIR, 0.8)  # Con una sola página no hay nada que elegir.
            foto("repetir-misma-pagina")
            pdf = firmar_abierto(origen)
        comprobar(origen.read_bytes(), pdf, ("--x", "28", "--y", "668", "--repetir", "1,318,668"))

    def quitar():
        origen = abrir(TRES)
        with Ventana(origen):
            clic(REPETIR, 0.8)
            clic(PAGINA[2], 1)
            clic(REPETIR, 0.8)
            clic(PAGINA[2], 1)
            foto("repetir-tres")
            # El tercero quedó a la derecha, y la barra con él.
            clic((QUITAR[0] + 276, QUITAR[1]), 0.8)
            clic(QUITAR, 0.8)
            foto("repetir-quitado")
            pdf = firmar_abierto(origen)
        comprobar(TRES, pdf, ("--x", "28", "--y", "668"))

    def con_zoom():
        origen = abrir(TRES)
        with Ventana(origen):
            clic(REPETIR, 0.8)
            clic(PAGINA[3], 1)
            for _ in range(3):
                clic((895 if MAC else 862, 30))  # En Mac no está el botón de Office.
            clic((67, 266), 0.8)  # La página 2 no tiene avisos: sigue elegido el de la 3.
            foto("repetir-sin-aviso")
            clic((1111, 465), 1)  # Franja: tiene que ir a la 3 y dejar el aviso a la vista.
            foto("repetir-con-zoom")
            pdf = firmar_abierto(origen)
        comprobar(TRES, pdf, ("--x", "28", "--y", "668", "--repetir", "3,28,724,1,franja"))

    def ya_firmado():
        origen = documento("contrato.pdf")
        with Ventana(origen):
            primera = firmar_abierto(origen)
        origen = abrir(primera)
        with Ventana(origen):
            clic(REPETIR, 0.8)
            foto("repetir-ya-firmado")
            tecla("Escape")
            pdf = firmar_abierto(origen)
        pdf_valido(pdf, 2)

    def gaudi_dos():
        import gaudi

        origen = abrir(TRES)
        con_identidad()
        with Ventana(origen):
            clic(REPETIR, 0.8)
            clic(PAGINA[3], 1)
            clic(GAUDI, 0.8)
            clic(YA_ME_CONECTE, 0.6)
            clic(CONTINUAR, 1)
            clic(ABAJO, 1.5)
            copia = copia_para_gaudi(".pdf")
            preparada = copia.read_bytes()
            for pagina, cuantos in enumerate((1, 0, 1)):
                hoja = gaudi.PdfFileReader(BytesIO(preparada)).find_page_for_modification(pagina)[0].get_object()
                assert len(hoja["/Annots"] if "/Annots" in hoja else []) == cuantos, f"página {pagina + 1}"
            autor = gaudi.movil
            respuesta = gaudi.sellar(gaudi.con_evidencia(gaudi.firmar(preparada, autor), gaudi.evidencia(autor)))
            copia.write_bytes(respuesta)
            assert firmado(origen, "-firmado-gaudi") == respuesta
            sleep(1.5)
            foto("repetir-gaudi")

    caso("una firma con el aviso en dos páginas", otra_pagina)
    caso("dos avisos en la misma página", misma_pagina)
    caso("quita los avisos de más", quitar)
    caso("cambia el formato de un aviso que está en otra página", con_zoom)
    caso("no repite el aviso en un PDF ya firmado", ya_firmado)
    de_la_tarjeta = comun.persona
    caso("dos avisos con GAUDI", gaudi_dos)
    comun.persona = de_la_tarjeta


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
    preferencia = DATOS / "actualizaciones.json"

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
    ARCHIVO = DATOS / "recientes.json"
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
            DATOS.mkdir(parents=True, exist_ok=True)
            (DATOS / "preferencias.json").write_text(json.dumps({"tema": tema}))
            with Ventana():
                foto(f"inicio-vacio-{tema}")

    def lista():
        origen = preparar(30)
        for tema in ("oscuro", "claro"):
            (DATOS / "preferencias.json").write_text(json.dumps({"tema": tema}))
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
    if not MAC:  # Usa un `xdg-open` de mentira.
        caso("abre los recientes y avisa si uno ya no está", lista)
    caso("anota lo que se firma", anotado)


# --- Lo que solo pasa en macOS ---

def con_mac():
    AVISOS = DATOS / "avisos.json"
    en_mac = {"ESIGN_PRUEBA_MAC": "1", "ESIGN_PRUEBA_ACTUALIZACION": "disponible"}

    def tarjeta():
        origen = documento("contrato.pdf")
        AVISOS.unlink(missing_ok=True)
        with Ventana(**en_mac):
            foto("mac-inicio")
            assert not AVISOS.exists()
        with Ventana(origen, **en_mac):
            clic(CONTINUAR, 1)
            foto("mac-red-local")
            assert not AVISOS.exists(), "buscó la tarjeta sin explicar antes"
            tecla("Escape")
            esperar("recordar la explicación", lambda: AVISOS.exists() and json.loads(AVISOS.read_text()) == {"redLocal": True})
            sleep(1.5)
            foto("mac-pin")
            escribir(PIN)
            tecla("Return")
            firmado(origen)
        otro = origen.with_name("otro.pdf")
        otro.write_bytes(origen.read_bytes())
        (origen.with_name("otro-firmado.pdf")).unlink(missing_ok=True)
        with Ventana(otro, **en_mac):
            clic(CONTINUAR, 1.5)
            escribir(PIN)
            tecla("Return")
            firmado(otro)

    def avisos():
        documento("nota.pdf")
        with Ventana(**en_mac):
            clic((1190, 30), 0.8)
            foto("mac-acerca")
            tecla("Escape")
            sleep(0.4)
            foto("mac-novedad")
        with Ventana(**{**en_mac, "ESIGN_PRUEBA_MODULO": "/no/esta.so"}):
            foto("mac-requisitos")
        with Ventana(documento("carta.pdf"), **en_mac):
            clic(GAUDI, 0.8)
            foto("mac-gaudi")

    def privacidad():
        from hashlib import sha256

        documento("nota.pdf")
        DATOS.chmod(0o755)  # Un perfil de la versión anterior.
        solicitud = PARA_GAUDI / "firma-01234567"
        solicitud.mkdir(parents=True)
        copia = solicitud / "para-gaudi-01234567.pdf"
        copia.write_bytes(b"copia")
        marca = solicitud / ".esign"
        marca.write_bytes(sha256(copia.name.encode() + b"\0" + copia.read_bytes()).digest())
        ayer = time() - 25 * 3600
        os.utime(marca, (ayer, ayer))
        with Ventana(**en_mac):
            assert DATOS.stat().st_mode & 0o777 == 0o700
            esperar("la limpieza de la copia vencida", lambda: not solicitud.exists())

    if MAC:
        caso("protege el perfil anterior y retira una copia vencida al abrir", privacidad)
    caso("explica la red local una sola vez, antes de buscar la tarjeta", tarjeta)
    caso("avisa la versión nueva y el software que falta", avisos)


# --- Monitores chicos ---

def con_monitor():
    def probar(medida):
        def una():
            ancho, alto = map(int, medida.split("x"))
            chica = {"ESIGN_PRUEBA_MONITOR": medida}
            documento("nota.pdf")
            with Ventana(**chica) as v:
                hay = dict(l.split("=") for l in x("getwindowgeometry", "--shell", v.id).splitlines())
                foto(f"monitor-{medida}-inicio")
                assert int(hay["WIDTH"]) <= ancho and int(hay["HEIGHT"]) <= alto, hay
            with Ventana(documento("contrato.pdf"), **chica):
                foto(f"monitor-{medida}-editor")
                x("mousemove", ancho - 150, alto - 120, "click", "--repeat", 25, "--delay", 15, 5)
                sleep(0.5)
                foto(f"monitor-{medida}-abajo")
                clic((ancho - 170, alto - 79), 1.5)
                foto(f"monitor-{medida}-tarjeta")
                escribir(PIN)
                tecla("Return")
                firmado(T / "documentos" / "contrato.pdf")
            # Con la lista llena y un error a la vez.
            documento("nota.pdf")
            DATOS.mkdir(parents=True, exist_ok=True)
            (DATOS / "recientes.json").write_text(json.dumps({"documentos": [
                {"ruta": f"/no/esta/Contrato {i}-firmado.pdf", "cuando": int(time()), "metodo": "gaudi"} for i in range(20)]}))
            with Ventana(**chica):
                clic((ancho - 300, 196), 0.8)
                foto(f"monitor-{medida}-lleno")
            with Ventana(documento("contrato.pdf"), **chica):
                clic((ancho - 224, 30), 0.8)
                foto(f"monitor-{medida}-acerca")
        return una

    caso("Full HD al 100 %", probar("1264x860"))
    caso("laptop de 1366 × 768 al 125 %", probar("1080x535"))
    caso("Full HD al 200 %", probar("945x455"))


for que in ({"mac": con_mac, "monitor": con_monitor, "inicio": con_inicio, "tarjeta": con_tarjeta, "clave": con_clave, "gaudi": con_gaudi, "repetir": con_repetidos, "office": con_office, "acerca": con_acerca}[n] for n in sys.argv[1:]):
    que()
terminar()
