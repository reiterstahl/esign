from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import time
import unittest
from unittest.mock import Mock, patch

import firma_movil
import plataforma


AGENTE = ["/usr/bin/open", "-b", firma_movil.AGENTE_GAUDI_MACOS]


@contextmanager
def como_macos():
    """Simula macOS en los módulos que deciden según el sistema."""
    with ExitStack() as pila:
        for modulo in (plataforma, firma_movil):
            pila.enter_context(patch.object(modulo, "ES_MACOS", True))
            pila.enter_context(patch.object(modulo, "ES_WINDOWS", False))
        yield


class PruebasGaudiMacos(unittest.TestCase):
    def test_carpeta_visible_fuera_de_las_protegidas(self):
        with como_macos():
            carpeta = plataforma.carpeta_gaudi()
        self.assertEqual(carpeta, Path.home() / "eSign" / "GAUDI")
        self.assertNotIn("Library", carpeta.parts)

    def test_abre_el_agente_por_su_identificador(self):
        with como_macos(), patch.object(plataforma.subprocess, "run", return_value=Mock(returncode=0)) as ejecutar:
            self.assertTrue(firma_movil.abrir_agente_gaudi())
        self.assertEqual(ejecutar.call_args.args[0], AGENTE)

    def test_agente_ausente(self):
        with como_macos(), patch.object(plataforma.subprocess, "run", return_value=Mock(returncode=1)):
            self.assertFalse(firma_movil.abrir_agente_gaudi())

    def test_entrega_asistida_abre_el_agente_y_muestra_la_copia(self):
        copia = Path("/Users/andrea/eSign/GAUDI/firma-abc/para-gaudi-abc.pdf")
        with como_macos(), patch.object(plataforma.subprocess, "run", return_value=Mock(returncode=0)) as ejecutar, \
                patch.object(plataforma.subprocess, "Popen") as abrir:
            self.assertFalse(firma_movil.iniciar_gaudi(copia))
            self.assertTrue(firma_movil.entrega_asistida())
        self.assertEqual(ejecutar.call_args.args[0], AGENTE)
        self.assertEqual(abrir.call_args.args[0], ["/usr/bin/open", "-R", "--", str(copia)])


@unittest.skipUnless(os.environ.get("ESIGN_AGENTE_SIMULADO"), "requiere el agente simulado de GitHub Actions")
class PruebasAgenteSimulado(unittest.TestCase):
    """En macOS, con una app instalada con el identificador del Agente GAUDI que deja una marca al abrirse."""

    def setUp(self):
        self.marca = Path(os.environ["ESIGN_AGENTE_SIMULADO"])
        self.marca.unlink(missing_ok=True)

    def esperar_marca(self):
        limite = time.monotonic() + 20
        while time.monotonic() < limite and not self.marca.exists():
            time.sleep(0.5)
        return self.marca.exists()

    def test_abre_el_agente_instalado(self):
        self.assertTrue(firma_movil.abrir_agente_gaudi())
        self.assertTrue(self.esperar_marca())

    def test_prepara_la_copia_y_abre_el_agente(self):
        with TemporaryDirectory() as carpeta:
            copia = Path(carpeta) / "para-gaudi.pdf"
            copia.write_bytes(b"%PDF-1.7\n")
            self.assertFalse(firma_movil.iniciar_gaudi(copia))
            self.assertTrue(self.esperar_marca())
