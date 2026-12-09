from pathlib import Path
from tempfile import TemporaryDirectory
import sys
import unittest
from unittest.mock import patch
from uuid import uuid4

import menu_windows


class PruebasInstalacion(unittest.TestCase):
    def test_reconoce_la_carpeta_de_velopack(self):
        with TemporaryDirectory() as carpeta:
            raiz = Path(carpeta)
            (raiz / "current").mkdir()
            (raiz / "Update.exe").touch()
            self.assertEqual(menu_windows.instalacion_velopack(raiz / "current" / "eSign.exe"),
                             raiz / "current" / "eSign.exe")
            self.assertIsNone(menu_windows.instalacion_velopack(raiz / "eSign.exe"))
            (raiz / "Update.exe").unlink()
            self.assertIsNone(menu_windows.instalacion_velopack(raiz / "current" / "eSign.exe"))


@unittest.skipUnless(sys.platform == "win32", "El registro solo existe en Windows.")
class PruebasRegistro(unittest.TestCase):
    def setUp(self):
        import winreg

        self.winreg = winreg
        self.raiz = rf"Software\eSignPruebas-{uuid4().hex}"
        self.base = self.raiz + r"\Classes"
        self.addCleanup(menu_windows._borrar_arbol, winreg.HKEY_CURRENT_USER, self.raiz)
        self.enterContext(patch.object(menu_windows, "_avisar_al_explorador"))
        self.exe = r"C:\Users\prueba\AppData\Local\Reiterstahl.eSign\current\eSign.exe"

    def _valor(self, ruta, nombre=""):
        with self.winreg.OpenKey(self.winreg.HKEY_CURRENT_USER, f"{self.base}\\{ruta}") as clave:
            return self.winreg.QueryValueEx(clave, nombre)[0]

    def test_registra_el_verbo_y_abrir_con(self):
        menu_windows.registrar(self.exe, self.base)
        comando = f'"{self.exe}" "%1"'
        self.assertEqual(self._valor(menu_windows.VERBO), "Firmar con eSign")
        self.assertEqual(self._valor(menu_windows.VERBO, "MultiSelectModel"), "Player")
        self.assertEqual(self._valor(menu_windows.VERBO + r"\command"), comando)
        self.assertEqual(self._valor(menu_windows.PROGID + r"\shell\open\command"), comando)
        self.assertEqual(self._valor(menu_windows.APLICACION, "FriendlyAppName"), "eSign")
        # winreg entrega None para un REG_NONE vacío.
        self.assertIn(self._valor(menu_windows.ABRIR_CON, menu_windows.PROGID), (None, b""))
        self.assertTrue(menu_windows.registrado(self.exe, self.base))

    def test_asegurar_solo_escribe_si_falta_o_cambio_la_ruta(self):
        self.assertFalse(menu_windows.registrado(self.exe, self.base))
        self.assertTrue(menu_windows.asegurar(self.exe, self.base))
        self.assertFalse(menu_windows.asegurar(self.exe, self.base))
        otra = r"D:\eSign\current\eSign.exe"
        self.assertFalse(menu_windows.registrado(otra, self.base))
        self.assertTrue(menu_windows.asegurar(otra, self.base))
        self.assertIn(otra, self._valor(menu_windows.VERBO + r"\command"))

    def test_eliminar_respeta_otros_programas(self):
        winreg = self.winreg
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, f"{self.base}\\{menu_windows.ABRIR_CON}") as clave:
            winreg.SetValueEx(clave, "Otro.PDF", 0, winreg.REG_NONE, b"")
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, rf"{self.base}\SystemFileAssociations\.pdf\shell\Otro") as clave:
            winreg.SetValueEx(clave, "", 0, winreg.REG_SZ, "Otro programa")
        menu_windows.registrar(self.exe, self.base)
        menu_windows.eliminar(self.base)
        menu_windows.eliminar(self.base)
        self.assertFalse(menu_windows.registrado(self.exe, self.base))
        for ruta in (menu_windows.VERBO, menu_windows.PROGID, menu_windows.APLICACION):
            with self.assertRaises(FileNotFoundError):
                winreg.OpenKey(winreg.HKEY_CURRENT_USER, f"{self.base}\\{ruta}")
        with self.assertRaises(FileNotFoundError):
            self._valor(menu_windows.ABRIR_CON, menu_windows.PROGID)
        self.assertIn(self._valor(menu_windows.ABRIR_CON, "Otro.PDF"), (None, b""))
        self.assertEqual(self._valor(r"SystemFileAssociations\.pdf\shell\Otro"), "Otro programa")


if __name__ == "__main__":
    unittest.main()
