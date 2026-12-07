"""Restringe las consultas de certificados a direcciones IP públicas."""

from ipaddress import ip_address
from socket import socket

from aiohttp import ClientSession, TCPConnector
from pyhanko_certvalidator.fetchers.aiohttp_fetchers import AIOHttpFetcherBackend
from pyhanko_certvalidator.fetchers.api import FetchLimits


def _socket_publico(destino):
    familia, tipo, protocolo, _, direccion = destino
    ip = ip_address(direccion[0])
    ip = getattr(ip, "ipv4_mapped", None) or ip
    if not ip.is_global or ip.is_multicast:
        raise OSError("La validación de certificados solo admite destinos públicos.")
    return socket(familia, tipo, protocolo)


def sesion_publica():
    # El conector examina la IP resuelta al abrir cada conexión, también tras redirecciones.
    return ClientSession(connector=TCPConnector(socket_factory=_socket_publico))


def consultas_certificados(sesion):
    return AIOHttpFetcherBackend(sesion, limits=FetchLimits(max_requests=40, max_cert_requests=15))
