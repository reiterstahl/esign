from socket import AF_INET, SOCK_STREAM, IPPROTO_TCP
import unittest
from unittest.mock import patch

from red_certificados import _socket_publico


class PruebasRedCertificados(unittest.TestCase):
    def test_solo_abre_sockets_para_direcciones_publicas(self):
        with patch("red_certificados.socket") as abrir:
            for direccion in ("127.0.0.1", "10.0.0.1", "169.254.5.2", "::1", "::ffff:10.0.0.1", "224.0.0.1"):
                with self.subTest(direccion=direccion), self.assertRaises(OSError):
                    _socket_publico((AF_INET, SOCK_STREAM, IPPROTO_TCP, "", (direccion, 443)))
            abrir.assert_not_called()
            _socket_publico((AF_INET, SOCK_STREAM, IPPROTO_TCP, "", ("8.8.8.8", 443)))
            abrir.assert_called_once_with(AF_INET, SOCK_STREAM, IPPROTO_TCP)
