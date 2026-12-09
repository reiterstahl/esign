from pathlib import Path
from tempfile import TemporaryDirectory
import queue
import threading
import unittest
from unittest.mock import patch

import reenvio


class PruebasReenvio(unittest.TestCase):
    def setUp(self):
        self.datos = Path(self.enterContext(TemporaryDirectory()))

    def _buzon(self):
        buzon = reenvio.Buzon(self.datos)
        self.addCleanup(buzon.cerrar)
        return buzon

    def _esperar_pendientes(self, buzon, cantidad):
        rutas = []
        for _ in range(100):
            rutas += buzon.pendientes()
            if len(rutas) >= cantidad:
                return rutas
            reenvio.time.sleep(0.05)
        return rutas

    def test_la_ventana_abierta_recibe_las_rutas(self):
        buzon = self._buzon()
        self.assertTrue(reenvio.enviar(self.datos, [r"C:\Docs\uno.pdf"], espera=5))
        self.assertTrue(reenvio.enviar(self.datos, [r"C:\Docs\dos.pdf"], espera=5))
        self.assertEqual(self._esperar_pendientes(buzon, 2), [r"C:\Docs\uno.pdf", r"C:\Docs\dos.pdf"])

    def test_sin_ventana_abierta_no_se_entrega(self):
        self.assertFalse(reenvio.enviar(self.datos, ["uno.pdf"], espera=0.3))

    def test_una_clave_distinta_no_entrega_nada(self):
        buzon = self._buzon()
        (self.datos / reenvio.CLAVE).write_bytes(b"otra clave")
        self.assertFalse(reenvio.enviar(self.datos, ["uno.pdf"], espera=0.3))
        self.assertEqual(buzon.pendientes(), [])

    def test_un_mensaje_que_no_es_lista_de_rutas_se_descarta(self):
        buzon = self._buzon()
        clave = (self.datos / reenvio.CLAVE).read_bytes()
        direccion, familia = reenvio._direccion(self.datos)
        with reenvio.Client(direccion, familia, authkey=clave) as conexion:
            conexion.send_bytes(b'{"ruta": 1}')
            with self.assertRaises(EOFError):
                conexion.recv_bytes()
        self.assertTrue(reenvio.enviar(self.datos, ["uno.pdf"], espera=5))
        self.assertEqual(self._esperar_pendientes(buzon, 1), ["uno.pdf"])

    def test_espera_a_que_la_ventana_termine_de_arrancar(self):
        buzones = []
        arranque = threading.Timer(0.6, lambda: buzones.append(self._buzon()))
        arranque.start()
        self.addCleanup(arranque.cancel)
        self.assertTrue(reenvio.enviar(self.datos, ["uno.pdf"], espera=5))
        self.assertEqual(self._esperar_pendientes(buzones[0], 1), ["uno.pdf"])

    def test_agrupa_los_pdf_que_llegan_seguidos(self):
        buzon = self._buzon()
        entregas = queue.Queue()
        with patch.object(reenvio, "AGRUPAR", 0.5):
            buzon.entregar_a(entregas.put)
            for nombre in ("uno.pdf", "dos.pdf", "tres.pdf"):
                self.assertTrue(reenvio.enviar(self.datos, [nombre], espera=5))
            self.assertEqual(entregas.get(timeout=5), ["uno.pdf", "dos.pdf", "tres.pdf"])
        buzon.entregar_a(lambda rutas: self.fail("Solo hay un destino."))
        self.assertTrue(reenvio.enviar(self.datos, [], espera=5))
        self.assertEqual(entregas.get(timeout=5), [])


if __name__ == "__main__":
    unittest.main()
