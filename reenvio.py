"""Pasa los PDF de un segundo arranque a la ventana de eSign que ya está abierta.

El Explorador de Windows abre un proceso por archivo. El primero queda con la ventana y escucha en un canal
local; los demás le mandan sus rutas y terminan. El canal exige una clave que solo puede leer el mismo
usuario, en su carpeta de datos, y los mensajes van como JSON (nunca pickle).
"""

import hashlib
import json
import os
import queue
import secrets
import threading
import time
from multiprocessing import AuthenticationError
from multiprocessing.connection import Client, Listener

from plataforma import ES_WINDOWS

CLAVE = "instancia.clave"
RECIBIDO = b"ok"
# Los procesos que lanza el Explorador llegan con uno o dos segundos de diferencia: se agrupan en una sola entrega.
AGRUPAR = 1.5
AGRUPAR_MAXIMO = 8.0


def _direccion(datos):
    if ES_WINDOWS:
        nombre = hashlib.sha256(os.path.normcase(str(datos.resolve())).encode("utf-8")).hexdigest()[:24]
        return rf"\\.\pipe\eSign-{nombre}", "AF_PIPE"
    return str(datos / "instancia.sock"), "AF_UNIX"


def _rutas_validas(contenido):
    rutas = json.loads(contenido.decode("utf-8"))
    if not isinstance(rutas, list) or not all(isinstance(ruta, str) for ruta in rutas):
        raise ValueError("Mensaje inválido.")
    return rutas


class Buzon:
    """Lado de la ventana abierta. Crear solo mientras se tiene el cerrojo de instancia."""

    def __init__(self, datos):
        datos.mkdir(parents=True, exist_ok=True)
        direccion, familia = _direccion(datos)
        if familia == "AF_UNIX":
            # Con el cerrojo tomado, un socket que quedó de antes es de un proceso que ya terminó.
            try:
                os.unlink(direccion)
            except FileNotFoundError:
                pass
        clave = secrets.token_bytes(32)
        self._oyente = Listener(direccion, familia, authkey=clave)
        temporal = datos / f"{CLAVE}.{os.getpid()}"
        descriptor = os.open(temporal, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(descriptor, "wb") as archivo:
            archivo.write(clave)
        os.replace(temporal, datos / CLAVE)
        self._cola = queue.Queue()
        self._destino = None
        self._cerrojo = threading.Lock()
        self._cerrado = False
        threading.Thread(target=self._escuchar, name="eSign-buzon", daemon=True).start()

    def _escuchar(self):
        while True:
            try:
                conexion = self._oyente.accept()
            except (AuthenticationError, EOFError, OSError, ValueError):
                if self._cerrado:
                    return
                continue
            with conexion:
                try:
                    rutas = _rutas_validas(conexion.recv_bytes(64 * 1024))
                    self._cola.put(rutas)
                    conexion.send_bytes(RECIBIDO)
                except (EOFError, OSError, ValueError, UnicodeDecodeError):
                    continue

    def pendientes(self):
        """Rutas recibidas hasta ahora, sin esperar."""
        rutas = []
        while True:
            try:
                rutas += self._cola.get_nowait()
            except queue.Empty:
                return rutas

    def entregar_a(self, funcion):
        """Desde ahora cada grupo de rutas recibido se entrega a funcion(rutas), en un hilo propio."""
        with self._cerrojo:
            if self._destino is not None:
                return
            self._destino = funcion
        threading.Thread(target=self._entregar, name="eSign-entregas", daemon=True).start()

    def _entregar(self):
        while True:
            rutas = list(self._cola.get())
            limite = time.monotonic() + AGRUPAR_MAXIMO
            while (espera := min(AGRUPAR, limite - time.monotonic())) > 0:
                try:
                    rutas += self._cola.get(timeout=espera)
                except queue.Empty:
                    break
            try:
                self._destino(rutas)
            except Exception:
                # Un PDF que no se pudo entregar no detiene el buzón.
                pass

    def cerrar(self):
        self._cerrado = True
        self._oyente.close()


def enviar(datos, rutas, espera=30.0):
    """Manda las rutas a la ventana abierta. Reintenta mientras esa ventana termina de arrancar."""
    direccion, familia = _direccion(datos)
    mensaje = json.dumps([str(ruta) for ruta in rutas]).encode("utf-8")
    limite = time.monotonic() + espera
    while True:
        try:
            clave = (datos / CLAVE).read_bytes()
            with Client(direccion, familia, authkey=clave) as conexion:
                conexion.send_bytes(mensaje)
                if conexion.recv_bytes(16) == RECIBIDO:
                    return True
        except (AuthenticationError, EOFError, OSError, ValueError):
            pass
        if time.monotonic() >= limite:
            return False
        time.sleep(0.25)
