import importlib.util
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch


@unittest.skipUnless(importlib.util.find_spec("velopack"), "Velopack solo se instala en Windows")
class PruebasArranqueWindows(unittest.TestCase):
    def setUp(self):
        import inicio_firma

        self.inicio = inicio_firma
        self.datos = Path(self.enterContext(TemporaryDirectory()))
        self.gestor = Mock()
        self.gestor.get_update_pending_restart.return_value = None
        self.gestor.check_for_updates.return_value = object()
        self.enterContext(patch.object(inicio_firma, "_gestor", return_value=self.gestor))
        self.enterContext(patch.object(inicio_firma, "automaticas", return_value=False))

    def descargar(self, **opciones):
        return self.inicio._descargar_actualizacion(r"C:\canal", self.datos, "1.0.0", **opciones)

    def test_la_descarga_pedida_no_depende_de_las_automaticas(self):
        estados = self.inicio.EstadoActualizacion
        self.assertEqual(self.descargar(descargar=True), estados.DISPONIBLE)
        self.gestor.download_updates.assert_not_called()
        self.assertEqual(self.descargar(descargar=True, forzar=True), estados.PREPARADA)
        self.gestor.download_updates.assert_called_once()

    def test_una_version_descargada_se_ofrece_para_instalar(self):
        self.gestor.get_update_pending_restart.return_value = object()
        self.assertEqual(self.descargar(descargar=False), self.inicio.EstadoActualizacion.PREPARADA)

    def test_si_la_busqueda_de_arranque_solo_consulto_el_boton_descarga(self):
        busqueda = self.inicio.BusquedaActualizaciones()
        # La búsqueda de arranque sigue corriendo y termina con «disponible» porque las automáticas están apagadas.
        busqueda._proceso = Mock(poll=Mock(side_effect=[None, 5]), wait=Mock(return_value=5))
        descarga = Mock(wait=Mock(return_value=2))
        with patch.object(self.inicio.subprocess, "Popen", return_value=descarga) as lanzar:
            self.assertEqual(busqueda.comprobar(True), "preparada")
        self.assertEqual(lanzar.call_args.args[0][1], self.inicio.DESCARGAR)

    def test_reiniciar_aplica_la_version_descargada(self):
        reinicio = self.inicio.ReinicioParaActualizar(r"C:\canal", self.datos)
        self.assertFalse(reinicio.aplicar())
        pendiente = object()
        self.gestor.get_update_pending_restart.return_value = pendiente
        self.assertTrue(reinicio.aplicar())
        self.gestor.apply_updates_and_restart_with_args.assert_called_once_with(pendiente, [])


if __name__ == "__main__":
    unittest.main()
