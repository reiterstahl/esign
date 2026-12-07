"""Abre la ventana de eSign en macOS con un PDF de prueba, revisa la interfaz y guarda capturas.

Lo usa GitHub Actions: python macos/probar_ventana.py <carpeta-de-capturas>
Sale con código 1 si la interfaz no queda como se espera.
"""

import json
from pathlib import Path
import sys
from tempfile import mkdtemp
import threading
import time

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))

import AppKit  # noqa: E402
from PyObjCTools import AppHelper  # noqa: E402
import pypdfium2 as pdfium  # noqa: E402
import webview  # noqa: E402
from webview.platforms.cocoa import BrowserView  # noqa: E402

import firma_app  # noqa: E402
import plataforma  # noqa: E402


CAPTURAS = Path(sys.argv[1] if len(sys.argv) > 1 else "capturas")
ESTADO = """JSON.stringify({
  pantalla: document.body.dataset.pantalla,
  sistema: document.documentElement.dataset.sistema,
  office: document.getElementById("abrir-office").hidden,
  pagina: (document.getElementById("imagen-pagina").getAttribute("src") || "").startsWith("data:image"),
  aviso: (document.getElementById("imagen-aviso").getAttribute("src") || "").startsWith("data:image"),
  estilos: document.querySelectorAll(".estilo img[src^='data:image']").length,
  error: [...document.querySelectorAll(".error:not([hidden])")].map((e) => e.textContent).join(" | "),
})"""


GAUDI = """ir("espera"); mostrarEsperaGaudi({ asistida: true, abierta: false, archivo: "para-gaudi-abc123.pdf",
  carpeta: "/Users/andrea/eSign/GAUDI/firma-abc123", ruta: "/Users/andrea/eSign/GAUDI/firma-abc123/para-gaudi-abc123.pdf" });
clearTimeout(revisionGaudi);"""
ESTADO_GAUDI = """JSON.stringify({
  boton: !document.getElementById("mostrar-copia-gaudi").hidden,
  pasos: document.getElementById("pasos").textContent,
  nota: document.getElementById("nota-pasos").textContent,
})"""


def documento_de_prueba():
    ruta = Path(mkdtemp()) / "contrato.pdf"
    with pdfium.PdfDocument.new() as pdf:
        for _ in range(3):
            pdf.new_page(612, 792).close()
        pdf.save(ruta)
    return ruta


def esperar(condicion, segundos=60):
    limite = time.monotonic() + segundos
    while time.monotonic() < limite:
        valor = condicion()
        if valor:
            return valor
        time.sleep(0.5)
    return None


def capturar(ventana, nombre):
    """Captura el contenido de la ventana con WebKit, sin pedir permiso para grabar la pantalla."""
    vista = BrowserView.instances[ventana.uid].webview
    listo = threading.Event()

    def guardar(imagen, error):
        if imagen is not None:
            mapa = AppKit.NSBitmapImageRep.imageRepWithData_(imagen.TIFFRepresentation())
            datos = mapa.representationUsingType_properties_(AppKit.NSBitmapImageFileTypePNG, {})
            datos.writeToFile_atomically_(str(CAPTURAS / nombre), True)
        listo.set()

    AppHelper.callAfter(lambda: vista.takeSnapshotWithConfiguration_completionHandler_(None, guardar))
    listo.wait(30)
    return (CAPTURAS / nombre).is_file()


def main():
    CAPTURAS.mkdir(parents=True, exist_ok=True)
    plataforma.preparar_proceso()
    aplicacion = firma_app.Aplicacion(None, documento_de_prueba())
    ventana = webview.create_window("eSign", str(firma_app.WEB / "index.html"), js_api=aplicacion,
                                    width=1280, height=860, min_size=(820, 620))
    aplicacion._conectar(ventana)
    resultado = {}

    def revisar():
        try:
            if not ventana.events.loaded.wait(60):
                resultado["error"] = "La ventana no terminó de cargar."
                return
            estado = esperar(lambda: (e := json.loads(ventana.evaluate_js(ESTADO) or "{}")).get("pagina")
                             and e.get("aviso") and e.get("estilos") >= 10 and e)
            resultado["estado"] = estado or json.loads(ventana.evaluate_js(ESTADO) or "{}")
            time.sleep(1)
            resultado["captura_clara"] = capturar(ventana, "editor-claro.png")
            ventana.evaluate_js('document.getElementById("cambiar-tema").click()')
            time.sleep(1.5)
            resultado["captura_oscura"] = capturar(ventana, "editor-oscuro.png")
            # Pantalla de espera de GAUDI con la entrega asistida de macOS, sin una solicitud real.
            ventana.evaluate_js(GAUDI)
            time.sleep(1)
            resultado["gaudi"] = json.loads(ventana.evaluate_js(ESTADO_GAUDI) or "{}")
            resultado["captura_gaudi"] = capturar(ventana, "gaudi-espera.png")
        except Exception as error:  # Se informa al final, con el resto del resultado.
            resultado["error"] = repr(error)
        finally:
            ventana.destroy()

    webview.start(revisar, http_server=True)
    print(json.dumps(resultado, ensure_ascii=False, indent=2))
    estado = resultado.get("estado") or {}
    correcto = (not resultado.get("error") and estado.get("pantalla") == "editor" and estado.get("sistema") == "macos"
                and estado.get("office") is True and estado.get("pagina") and estado.get("aviso")
                and estado.get("estilos", 0) >= 10 and not estado.get("error") and resultado.get("captura_clara")
                and resultado.get("gaudi", {}).get("boton") and "Option + F" in resultado.get("gaudi", {}).get("pasos", ""))
    sys.exit(0 if correcto else 1)


if __name__ == "__main__":
    main()
