from contextlib import contextmanager, ExitStack
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
from types import SimpleNamespace
import unittest
from unittest.mock import AsyncMock, Mock, patch

import pkcs11
import pypdfium2 as pdfium

import firma_app
from test_firma_propia import imagen as imagen_firma
import firma_visible
import firmar_pdf


class TokenDePrueba:
    def __init__(self, serie, certificado, error_pin=None):
        self.label = "BCCR"
        self.serial = serie
        self.certificado = certificado
        self.error_pin = error_pin
        self.intentos_pin = 0

    @contextmanager
    def open(self, **opciones):
        if "user_pin" in opciones:
            self.intentos_pin += 1
            if self.error_pin:
                raise self.error_pin
        yield self

    def get_objects(self, filtros):
        return iter(({pkcs11.Attribute.VALUE: self.certificado, pkcs11.Attribute.LABEL: "Firma"},))


class PruebasTarjeta(unittest.TestCase):
    def setUp(self):
        recursos = self.enterContext(ExitStack())
        carpeta = Path(recursos.enter_context(TemporaryDirectory()))
        modulo = carpeta / "lector.dll"
        modulo.touch()
        self.origen = carpeta / "original.pdf"
        with pdfium.PdfDocument.new() as pdf:
            pdf.new_page(612, 792).close()
            pdf.save(self.origen)
        self.original = self.origen.read_bytes()
        self.biblioteca = Mock()
        self.biblioteca.get_slots.side_effect = pkcs11.PKCS11Error("No token matching criteria")
        recursos.enter_context(patch.object(pkcs11, "lib", return_value=self.biblioteca))
        certificados = SimpleNamespace(Certificate=SimpleNamespace(load=self._certificado))
        recursos.enter_context(patch.object(firma_visible, "x509", certificados))
        recursos.enter_context(patch.object(firma_app, "cargar_identidad", return_value=None))
        recursos.enter_context(patch.object(firma_app, "carpeta_datos", return_value=carpeta))
        recursos.enter_context(patch.object(firma_app, "sleep"))
        recursos.enter_context(patch.object(firmar_pdf, "PKCS11Signer", return_value=Mock(ensure_objects_loaded=AsyncMock())))
        self.firmar_pdf = recursos.enter_context(patch.object(firmar_pdf, "firmar_pdf", new_callable=AsyncMock))
        self.app = firma_app.Aplicacion(modulo=modulo, archivo=self.origen)
        self.app._ventana = Mock()
        self.app.iniciar()
        self.app.proponer_destino()
        self.opciones = {"estilo": "roseta", "formato": "estandar", "fondo": "oscuro",
                         "pagina": 0, "x": 24, "y": 24, "escala": 1}

    @staticmethod
    def _certificado(contenido):
        return SimpleNamespace(
            key_usage_value=SimpleNamespace(native={"non_repudiation"}),
            subject=SimpleNamespace(native={"common_name": "Andrea Morales Vega (FIRMA)", "serial_number": "CPF-01-0123-4567"}),
            issuer=SimpleNamespace(native={"common_name": "CA de prueba"}),
            dump=lambda: contenido,
        )

    def test_firma_con_el_token_recien_detectado(self):
        previo = TokenDePrueba(b"serie-previa", b"certificado-a")
        actual = TokenDePrueba(b"serie-actual", b"certificado-a")
        self.biblioteca.get_tokens.side_effect = [[previo], [], [actual]]
        self.assertIn("identidad", self.app.buscar_tarjeta())
        self.assertIn("archivo", self.app.firmar(self.opciones, "1234"))
        self.assertEqual((previo.intentos_pin, actual.intentos_pin), (0, 1))
        self.biblioteca.get_slots.assert_not_called()
        self.firmar_pdf.assert_awaited_once()
        self.assertEqual(self.origen.read_bytes(), self.original)

    def test_tarjeta_ausente_permite_reintentar_sin_probar_el_pin(self):
        anterior = TokenDePrueba(b"serie-privada", b"certificado-a")
        self.biblioteca.get_tokens.side_effect = [[anterior], [], []]
        self.app.buscar_tarjeta()
        respuesta = self.app.firmar(self.opciones, "1234")
        self.assertTrue(respuesta["revisarTarjeta"])
        self.assertNotIn("serie-privada", respuesta["error"])
        self.assertEqual(anterior.intentos_pin, 0)
        self.firmar_pdf.assert_not_awaited()

    def test_cambio_de_certificado_exige_nueva_confirmacion(self):
        anterior = TokenDePrueba(b"misma-serie", b"certificado-a")
        sustituta = TokenDePrueba(b"misma-serie", b"certificado-b")
        self.biblioteca.get_tokens.side_effect = [[anterior], [sustituta]]
        self.app.buscar_tarjeta()
        respuesta = self.app.firmar(self.opciones, "1234")
        self.assertTrue(respuesta["revisarTarjeta"])
        self.assertIn("La tarjeta cambió", respuesta["error"])
        self.assertEqual(sustituta.intentos_pin, 0)
        self.firmar_pdf.assert_not_awaited()

    def test_pin_incorrecto_no_se_reintenta(self):
        token = TokenDePrueba(b"serie", b"certificado-a", error_pin=pkcs11.PinIncorrect())
        self.biblioteca.get_tokens.return_value = [token]
        self.app.buscar_tarjeta()
        respuesta = self.app.firmar(self.opciones, "1234")
        self.assertTrue(respuesta["pinIncorrecto"])
        self.assertEqual(token.intentos_pin, 1)
        self.firmar_pdf.assert_not_awaited()

    def test_desconexion_al_abrir_sesion_muestra_accion_de_recuperacion(self):
        token = TokenDePrueba(b"serie", b"certificado-a", error_pin=pkcs11.DeviceRemoved("datos del controlador"))
        self.biblioteca.get_tokens.return_value = [token]
        self.app.buscar_tarjeta()
        respuesta = self.app.firmar(self.opciones, "1234")
        self.assertTrue(respuesta["revisarTarjeta"])
        self.assertNotIn("datos del controlador", respuesta["error"])
        self.assertEqual(token.intentos_pin, 1)
        self.firmar_pdf.assert_not_awaited()

    def test_al_abrir_se_suman_los_pdf_que_mando_el_explorador(self):
        otro = self.origen.with_name("otro.pdf")
        otro.write_bytes(self.original)
        buzon = Mock(pendientes=Mock(return_value=[str(otro)]))
        app = firma_app.Aplicacion(archivo=self.origen, buzon=buzon)
        app._ventana = Mock()
        estado = app.iniciar()
        self.assertEqual([doc["nombre"] for doc in estado["documentos"]], ["original.pdf", "otro.pdf"])
        buzon.entregar_a.assert_called_once_with(app._recibir)

    def test_pdf_del_explorador_espera_a_que_termine_la_firma(self):
        otro = self.origen.with_name("otro.pdf")
        otro.write_bytes(self.original)
        avisos = []
        self.app._avisar = lambda evento, detalle: avisos.append((evento, detalle))
        self.app._ocupado.acquire()
        hilo = Thread(target=self.app._recibir, args=([str(otro)],))
        hilo.start()
        hilo.join(0.2)
        self.assertEqual(avisos, [])
        self.app._ocupado.release()
        hilo.join(5)
        self.assertFalse(hilo.is_alive())
        [(evento, detalle)] = avisos
        self.assertEqual(evento, "abierto")
        self.assertEqual([doc["nombre"] for doc in detalle["documentos"]], ["otro.pdf"])

    def test_reiniciar_para_instalar_cierra_y_pide_la_actualizacion(self):
        self.assertIn("error", self.app.reiniciar_para_actualizar())
        reinicio = Mock(pedido=False)
        reinicio.pendiente.return_value = (Mock(), None)
        self.app._reinicio = reinicio
        self.assertIn("error", self.app.reiniciar_para_actualizar())
        self.app._ventana.destroy.assert_not_called()
        reinicio.pendiente.return_value = (Mock(), object())
        self.app.reiniciar_para_actualizar()
        self.assertTrue(reinicio.pedido)
        self.app._ventana.destroy.assert_called_once()

    def test_en_macos_el_pedido_de_red_local_se_explica_una_sola_vez(self):
        with patch.object(firma_app, "ES_MACOS", True):
            self.assertTrue(self.app.iniciar()["explicarRedLocal"])
            self.app.marcar_red_local_explicada()
            self.assertFalse(self.app.iniciar()["explicarRedLocal"])
        self.assertFalse(self.app.iniciar()["explicarRedLocal"])

    def test_la_interfaz_se_carga_desde_el_disco_sin_servidor(self):
        direccion = firma_app.direccion_interfaz()
        self.assertTrue(direccion.startswith("file://") and direccion.endswith("/web/index.html"))
        # pywebview arranca su servidor si se lo piden o si la dirección es una ruta local.
        self.assertFalse(firma_app.webview.util.is_local_url(direccion))
        with patch.object(firma_app.webview, "create_window"), patch.object(firma_app.webview, "start") as iniciar, \
                patch("sys.argv", ["eSign"]), patch.object(firma_app, "preparar_proceso"):
            firma_app.main(version="1.0.0")
        self.assertIs(iniciar.call_args.kwargs["http_server"], False)

    def test_mi_firma_se_carga_ajusta_guarda_y_queda_para_la_proxima(self):
        archivo = self.origen.with_name("firma.png")
        archivo.write_bytes(imagen_firma())
        self.app._ventana.create_file_dialog.return_value = (str(archivo),)
        respuesta = self.app.cargar_imagen_firma(None, {"modo": "tarjeta"}, 1)
        self.assertEqual(set(respuesta["fondos"]), {"estandar", "franja", "cuadro"})
        self.assertTrue(respuesta["imagen"].startswith("data:image/png"))
        self.assertEqual(respuesta["zonas"]["franja"], (4, 3, 92, 34))
        fondos = self.app.fondos_mi_firma("izquierda", {"modo": "tarjeta"}, 1)
        self.assertEqual(fondos["zonas"]["estandar"], (4, 6, 118, 84))
        self.assertIn("error", self.app.fondos_mi_firma("abajo", {}, 1))
        self.assertEqual(self.app.guardar_mi_firma({"distribucion": "izquierda", "tamano": 0.7}), {"guardada": True})

        otra = firma_app.Aplicacion(archivo=self.origen)
        otra._ventana = Mock()
        self.assertTrue(otra.iniciar()["miFirma"])
        diseno = otra._diseno({"estilo": "mifirma", "formato": "estandar", "fondo": "oscuro"})
        self.assertEqual((diseno.firma_propia.distribucion, diseno.firma_propia.tamano), ("izquierda", 0.7))
        otra.quitar_mi_firma()
        self.assertIsNone(firma_app.Aplicacion(archivo=self.origen)._firma_propia)

    def test_mi_firma_rechaza_una_imagen_chica(self):
        archivo = self.origen.with_name("chica.png")
        archivo.write_bytes(imagen_firma((500, 120)))
        self.app._ventana.create_file_dialog.return_value = (str(archivo),)
        self.assertIn("800 × 200", self.app.cargar_imagen_firma(None, {}, 1)["error"])
        self.assertIn("error", self.app.guardar_mi_firma({}))

    def test_lote_conserva_copias_si_se_pierde_la_tarjeta(self):
        otro = self.origen.with_name("otro.pdf")
        otro.write_bytes(self.original)
        self.app._ventana.create_file_dialog.return_value = (str(self.origen), str(otro))
        seleccion = self.app.elegir_pdf()
        posiciones = [dict(id=doc["id"], aviso={**self.opciones, "huella": seleccion["documento"]["huella"]})
                      for doc in seleccion["documentos"]]
        token = TokenDePrueba(b"serie", b"certificado-a")
        self.biblioteca.get_tokens.side_effect = [[token], [token], [], []]
        self.app.buscar_tarjeta()

        async def guardar(contenido, destino, *args, **kwargs):
            destino.write_bytes(contenido)

        self.firmar_pdf.side_effect = guardar
        respuesta = self.app.firmar_lote(posiciones, "1234")
        self.assertTrue(respuesta["revisarTarjeta"])
        self.assertEqual(respuesta["fallo"], posiciones[1]["id"])
        self.assertEqual([doc["archivo"] for doc in respuesta["resultados"]], ["original-firmado.pdf"])
        self.assertTrue(self.origen.with_name("original-firmado.pdf").is_file())
        self.assertFalse(otro.with_name("otro-firmado.pdf").exists())
        self.assertEqual(token.intentos_pin, 1)


def fallo_de_validacion(clase):
    """El SigningError que levanta pyHanko cuando no valida el certificado de la tarjeta."""
    motivo = clase.__new__(clase)
    Exception.__init__(motivo, "detalle")
    try:
        raise firma_app.SigningError("The signer's certificate could not be validated") from motivo
    except firma_app.SigningError as error:
        return error


class PruebasCertificadoNoValidado(unittest.TestCase):
    def respuesta(self, clase):
        explicacion = firma_app._certificado_no_validado(fallo_de_validacion(clase))
        return firma_app._respuesta_error(explicacion)

    def test_sin_cadena_sugiere_actualizar_el_software(self):
        respuesta = self.respuesta(firma_app.PathBuildingError)
        self.assertTrue(respuesta["actualizarSoftware"])
        self.assertIn("Soporte Firma Digital", respuesta["error"])

    def test_explica_los_motivos_conocidos_sin_culpar_al_software(self):
        for clase, texto in ((firma_app.RevokedError, "revocado"), (firma_app.ExpiredError, "venció"),
                             (firma_app.NotYetValidError, "fecha y la hora"),
                             (firma_app.InsufficientRevinfoError, "conexión a internet")):
            with self.subTest(clase=clase.__name__):
                respuesta = self.respuesta(clase)
                self.assertIn(texto, respuesta["error"])
                self.assertFalse(respuesta["actualizarSoftware"])

    def test_otros_errores_de_firma_no_cambian(self):
        self.assertIsNone(firma_app._certificado_no_validado(firma_app.SigningError("otro")))

    def test_la_firma_entrega_la_explicacion(self):
        aplicacion = firma_app.Aplicacion.__new__(firma_app.Aplicacion)
        tarjeta = SimpleNamespace(configuracion=SimpleNamespace(signing_certificate=SimpleNamespace(dump=lambda: b"c")),
                                  token=None)
        aplicacion._tarjeta = tarjeta
        aplicacion._leer_tarjeta = lambda: tarjeta
        with patch("firma_app.firmar_con_pkcs11", AsyncMock(side_effect=fallo_de_validacion(firma_app.PathBuildingError))), \
                patch("firma_app.leer_zona_windows", return_value=None), \
                self.assertRaises(firma_app.CertificadoNoValidado) as contexto:
            aplicacion._firmar_con_tarjeta(b"%PDF", Path("x.pdf"), None, "1234", [], aviso=None, avance=None,
                                           origen=Path("x.pdf"))
        self.assertTrue(contexto.exception.actualizar_software)
