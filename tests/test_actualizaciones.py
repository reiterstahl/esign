from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import importlib.util
import os
from time import time

from actualizaciones import AvanceDescarga, Publicacion, automaticas, avance_descarga, guardar_automaticas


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

    def test_informa_el_avance_de_la_descarga_y_lo_limpia(self):
        self.assertIsNone(avance_descarga(self.carpeta))
        avance = AvanceDescarga(self.carpeta)
        for porcentaje in (0, 37, 37, 150):
            avance(porcentaje)
        self.assertEqual(avance_descarga(self.carpeta), 100)
        avance.terminar()
        self.assertIsNone(avance_descarga(self.carpeta))

    def test_ignora_un_avance_viejo_o_invalido(self):
        avance = AvanceDescarga(self.carpeta)
        avance(40)
        viejo = time() - 600
        os.utime(avance.ruta, (viejo, viejo))
        self.assertIsNone(avance_descarga(self.carpeta))
        avance.ruta.write_text('{"porcentaje": "40"}', encoding="utf-8")
        self.assertIsNone(avance_descarga(self.carpeta))

    def test_un_error_al_informar_no_interrumpe_la_descarga(self):
        avance = AvanceDescarga(self.carpeta / "no-existe" / "tampoco")
        with patch("actualizaciones.guardar_json", side_effect=OSError("disco lleno")):
            avance(10)
        avance("no es un número")


@unittest.skipUnless(importlib.util.find_spec("sigstore"), "sigstore solo se instala en Windows")
class PruebasFirmaReal(unittest.TestCase):
    """Manifiesto y firma publicados con eSign 1.1.2, verificados con la raíz de confianza que trae sigstore."""

    def setUp(self):
        carpeta = Path(__file__).with_name("datos")
        self.manifiesto = (carpeta / "releases.win.json").read_bytes()
        self.firma = (carpeta / "releases.win.json.sigstore.json").read_bytes()

    def test_verifica_el_manifiesto_publicado(self):
        self.assertEqual(Publicacion.verificar(self.manifiesto, self.firma).version, "1.1.2")

    def test_rechaza_un_manifiesto_alterado(self):
        with self.assertRaises(Exception):
            Publicacion.verificar(self.manifiesto.replace(b"1.1.2", b"9.9.9"), self.firma)
