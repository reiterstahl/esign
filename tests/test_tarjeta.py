from contextlib import contextmanager, ExitStack
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import AsyncMock, Mock, patch

import pkcs11
import pypdfium2 as pdfium

import firma_app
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
