from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from actualizaciones import Publicacion, automaticas, guardar_automaticas


class PruebasActualizaciones(unittest.TestCase):
    def setUp(self):
        self.carpeta = Path(self.enterContext(TemporaryDirectory()))
        self.enterContext(patch("actualizaciones.carpeta_datos", return_value=self.carpeta))
        self.verificar = self.enterContext(patch("actualizaciones._verificar"))
        self.paquete = b"paquete de prueba"
        self.metadatos = {"PackageId": "Reiterstahl.eSign", "Type": "Full", "Version": "1.1.2",
                          "FileName": "Reiterstahl.eSign-1.1.2-full.nupkg", "Size": len(self.paquete),
                          "SHA256": sha256(self.paquete).hexdigest()}

    def manifiesto(self):
        return json.dumps({"Assets": [self.metadatos]}).encode()

    def test_respeta_la_preferencia_entre_arranques(self):
        self.assertTrue(automaticas())
        guardar_automaticas(False)
        self.assertFalse(automaticas())
        guardar_automaticas(True)
        self.assertTrue(automaticas())

    def test_solo_considera_versiones_nuevas_con_manifiesto_verificado(self):
        with patch("actualizaciones._leer", side_effect=[self.manifiesto(), b"firma"]):
            self.assertIsNone(Publicacion.consultar("https://ejemplo.invalid/", "1.1.2"))
        self.verificar.assert_called_once_with(self.manifiesto(), b"firma")
        self.verificar.side_effect = ValueError("firma incorrecta")
        with patch("actualizaciones._leer", side_effect=[self.manifiesto(), b"firma incorrecta"]):
            with self.assertRaisesRegex(ValueError, "firma incorrecta"):
                Publicacion.consultar("https://ejemplo.invalid/", "1.1.1")

    def test_compara_el_paquete_con_el_manifiesto_recuperado(self):
        publicacion = Publicacion.verificar(self.manifiesto(), b"firma")
        publicacion.guardar(self.carpeta)
        publicacion = Publicacion.recuperar(self.carpeta)
        archivo = self.carpeta / publicacion.nombre
        archivo.write_bytes(self.paquete)
        self.assertTrue(publicacion.coincide(archivo))
        archivo.write_bytes(self.paquete.upper())
        self.assertFalse(publicacion.coincide(archivo))

    def test_rechaza_paquete_de_otro_canal_o_sin_sha256(self):
        for cambios in ({"Type": "Delta"}, {"FileName": "../paquete.nupkg"}, {"SHA256": ""}):
            with self.subTest(cambios=cambios), patch.dict(self.metadatos, cambios):
                with self.assertRaises(ValueError):
                    Publicacion.verificar(self.manifiesto(), b"firma")
