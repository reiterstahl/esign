import errno
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import plataforma


class PruebasPlataforma(unittest.TestCase):
    def setUp(self):
        self.carpeta = Path(self.enterContext(TemporaryDirectory()))

    def test_carpeta_de_datos_en_cada_sistema(self):
        with patch.object(plataforma, "ES_WINDOWS", True), patch.object(plataforma, "ES_MACOS", False), \
                patch.dict(os.environ, {"LOCALAPPDATA": r"C:\Users\Andrea\AppData\Local"}):
            self.assertEqual(plataforma.carpeta_datos(), Path(r"C:\Users\Andrea\AppData\Local") / "eSign")
        with patch.object(plataforma, "ES_WINDOWS", False), patch.object(plataforma, "ES_MACOS", True):
            self.assertEqual(plataforma.carpeta_datos(), Path.home() / "Library" / "Application Support" / "eSign")

    def test_rutas_del_controlador_en_macos(self):
        with patch.object(plataforma, "ES_WINDOWS", False), patch.object(plataforma, "ES_MACOS", True):
            self.assertEqual(plataforma.controladores_pkcs11()[0], Path("/Library/SCMiddleware/libidop11.dylib"))

    @unittest.skipIf(plataforma.ES_WINDOWS, "en Windows la publicación usa rename")
    def test_publicar_no_reemplaza_un_archivo_existente(self):
        temporal, destino = self.carpeta / "temporal.pdf", self.carpeta / "firmado.pdf"
        temporal.write_bytes(b"nuevo")
        destino.write_bytes(b"anterior")
        with self.assertRaises(FileExistsError):
            plataforma.publicar_sin_reemplazar(temporal, destino)
        self.assertEqual(destino.read_bytes(), b"anterior")

    @unittest.skipIf(plataforma.ES_WINDOWS, "en Windows la publicación usa rename")
    def test_publicar_en_una_unidad_sin_enlaces_duros(self):
        temporal, destino = self.carpeta / "temporal.pdf", self.carpeta / "firmado.pdf"
        temporal.write_bytes(b"firmado")
        with patch.object(plataforma.os, "link", side_effect=OSError(errno.EPERM, "Operation not permitted")):
            plataforma.publicar_sin_reemplazar(temporal, destino)
            self.assertEqual(destino.read_bytes(), b"firmado")
            with self.assertRaises(FileExistsError):
                plataforma.publicar_sin_reemplazar(temporal, destino)

    def test_la_marca_de_procedencia_se_omite_en_unidades_que_no_la_admiten(self):
        sin_flujos = OSError(22, "El nombre de archivo no es válido")
        sin_flujos.winerror = 123
        with patch.object(plataforma.Path, "write_bytes", side_effect=sin_flujos):
            plataforma.conservar_zona_windows(self.carpeta / "firmado.pdf", b"[ZoneTransfer]\r\nZoneId=3\r\n")
        otro = OSError(13, "Acceso denegado")
        otro.winerror = 5
        with patch.object(plataforma.Path, "write_bytes", side_effect=otro), self.assertRaises(OSError):
            plataforma.conservar_zona_windows(self.carpeta / "firmado.pdf", b"[ZoneTransfer]\r\nZoneId=3\r\n")

    def test_instancia_unica(self):
        with plataforma.instancia(self.carpeta) as primera:
            self.assertTrue(primera)
            with plataforma.instancia(self.carpeta) as segunda:
                self.assertFalse(segunda)
        with plataforma.instancia(self.carpeta) as de_nuevo:
            self.assertTrue(de_nuevo)
