"""Búsqueda de versiones nuevas en macOS: solo avisa y ofrece la página del release."""

from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from threading import Thread
import unittest
from unittest.mock import patch

from actualizaciones import PAQUETE_MACOS, version_nueva_macos
import firma_app
from inicio_macos import comprobador_de_versiones


def release(etiqueta="v1.2.0", recursos=(PAQUETE_MACOS, "Instalar-eSign.exe"), **otros):
    return {"tag_name": etiqueta, "html_url": f"https://github.com/reiterstahl/esign/releases/tag/{etiqueta}",
            "draft": False, "prerelease": False, "assets": [{"name": nombre} for nombre in recursos], **otros}


@contextmanager
def github_simulado(respuesta, estado=200):
    """Sirve una respuesta como la de la API de releases de GitHub."""
    class Manejador(BaseHTTPRequestHandler):
        def do_GET(self):
            cuerpo = json.dumps(respuesta).encode()
            self.send_response(estado)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(cuerpo)))
            self.end_headers()
            self.wfile.write(cuerpo)

        def log_message(self, *_):
            pass

    servidor = ThreadingHTTPServer(("127.0.0.1", 0), Manejador)
    Thread(target=servidor.serve_forever, daemon=True).start()
    try:
        yield f"http://127.0.0.1:{servidor.server_port}/releases/latest"
    finally:
        servidor.shutdown()
        servidor.server_close()


class PruebasVersionesMacos(unittest.TestCase):
    def consultar(self, respuesta, actual="1.1.3"):
        with github_simulado(respuesta) as fuente:
            return version_nueva_macos(actual, fuente)

    def test_ofrece_un_release_nuevo_con_el_dmg(self):
        self.assertEqual(self.consultar(release()), "1.2.0")

    def test_ignora_releases_sin_paquete_de_macos(self):
        self.assertIsNone(self.consultar(release(recursos=("Instalar-eSign.exe",))))

    def test_no_ofrece_la_misma_version_ni_una_anterior(self):
        self.assertIsNone(self.consultar(release("v1.1.3")))
        self.assertIsNone(self.consultar(release("v1.0.0")))

    def test_ignora_borradores_y_versiones_previas(self):
        self.assertIsNone(self.consultar(release(prerelease=True)))
        self.assertIsNone(self.consultar(release(draft=True)))

    def test_rechaza_releases_ajenos_o_mal_formados(self):
        for respuesta in (release(html_url="https://github.com/otra/esign/releases/tag/v9.0.0"),
                          release("9.0.0"), release("v9.0"), {"assets": []}):
            with self.subTest(respuesta=respuesta), self.assertRaises(ValueError):
                self.consultar(respuesta)

    def test_el_comprobador_informa_estados_de_acerca_de(self):
        with github_simulado(release()) as fuente:
            self.assertEqual(comprobador_de_versiones("1.1.3", fuente)(), "disponible")
            self.assertEqual(comprobador_de_versiones("1.2.0", fuente)(True), "al_dia")
        with github_simulado({}, estado=500) as fuente:
            self.assertEqual(comprobador_de_versiones("1.1.3", fuente)(), "error")


class PruebasRequisitos(unittest.TestCase):
    def test_en_windows_los_revisa_el_instalador(self):
        with patch("firma_app.ES_MACOS", False):
            self.assertIsNone(firma_app.Aplicacion._requisitos())

    def test_en_macos_informa_tarjeta_y_agente(self):
        with patch("firma_app.ES_MACOS", True), patch("firma_app.agente_gaudi_instalado", return_value=True), \
                patch("firma_app.controladores_pkcs11", return_value=()):
            self.assertEqual(firma_app.Aplicacion._requisitos(), {"tarjeta": False, "gaudi": True})

    def test_la_descarga_y_los_portales_abren_sitios_oficiales(self):
        aplicacion = firma_app.Aplicacion.__new__(firma_app.Aplicacion)
        with patch("firma_app.webbrowser.open") as abrir, patch("firma_app.ES_MACOS", True):
            aplicacion.abrir_instalador()
            aplicacion.abrir_portal("tarjeta")
            aplicacion.abrir_portal("gaudi")
        self.assertEqual([llamada.args[0] for llamada in abrir.call_args_list],
                         [firma_app.DESCARGA_MACOS, *firma_app.PORTALES.values()])


if __name__ == "__main__":
    unittest.main()
