"""Entrada del ejecutable y ciclo de actualización de la instalación Windows."""

import ctypes
import json
import logging
import msvcrt
import subprocess
import sys
from contextlib import contextmanager
from enum import IntEnum
from pathlib import Path
from threading import Lock
from urllib.parse import urlsplit

import velopack


CONFIGURACION = Path(__file__).with_name("distribucion.json")
BUSCAR = "--buscar-actualizaciones"
COMPROBAR = "--comprobar-actualizaciones"


class EstadoActualizacion(IntEnum):
    AL_DIA = 0
    ERROR = 1
    PREPARADA = 2
    SIN_CANAL = 3
    EN_CURSO = 4


class BusquedaActualizaciones:
    """Comparte la búsqueda de arranque con la solicitada desde la ventana."""

    def __init__(self):
        self._proceso = None
        self._cerrojo = Lock()

    def iniciar(self):
        with self._cerrojo:
            if self._proceso is None or self._proceso.poll() is not None:
                self._proceso = subprocess.Popen([sys.executable, COMPROBAR], creationflags=subprocess.CREATE_NO_WINDOW)
            return self._proceso

    def comprobar(self):
        try:
            return EstadoActualizacion(self.iniciar().wait()).name.lower()
        except (OSError, ValueError):
            return EstadoActualizacion.ERROR.name.lower()


@contextmanager
def instancia(carpeta, nombre="instancia.lock"):
    """Adquiere un cerrojo de Windows compartido entre procesos."""
    carpeta.mkdir(parents=True, exist_ok=True)
    with (carpeta / nombre).open("a+b") as archivo:
        archivo.seek(0)
        try:
            msvcrt.locking(archivo.fileno(), msvcrt.LK_NBLCK, 1)
        except OSError:
            yield False
        else:
            yield True


def _gestor(fuente):
    if fuente:
        # Este URL sirve los archivos del canal. Evita que Velopack lo trate como un repositorio de GitHub.
        origen = velopack.HttpSource(fuente) if urlsplit(fuente).scheme in {"http", "https"} else fuente
        gestor = velopack.UpdateManager(origen)
        if gestor.get_current_version() and not gestor.get_is_portable():
            return gestor


def _descargar_actualizacion(fuente, datos):
    paso = "iniciar el actualizador"
    try:
        gestor = _gestor(fuente)
        if gestor is None:
            return EstadoActualizacion.SIN_CANAL
        with instancia(datos, "actualizacion.lock") as disponible:
            if not disponible:
                return EstadoActualizacion.EN_CURSO
            if gestor.get_update_pending_restart() is not None:
                return EstadoActualizacion.PREPARADA
            paso = "consultar el canal de actualizaciones"
            actualizacion = gestor.check_for_updates()
            if actualizacion is None:
                return EstadoActualizacion.AL_DIA
            paso = "descargar el paquete de actualización"
            gestor.download_updates(actualizacion)
            return EstadoActualizacion.PREPARADA
    except Exception as error:
        datos.mkdir(parents=True, exist_ok=True)
        logging.basicConfig(filename=datos / "actualizaciones.log", level=logging.WARNING,
                            format="%(asctime)s %(message)s", encoding="utf-8")
        logging.warning("No se pudo %s (%s).", paso, type(error).__name__)
        return EstadoActualizacion.ERROR


def iniciar():
    velopack.App().set_auto_apply_on_startup(False).run()
    from firma_movil import carpeta_datos

    configuracion = json.loads(CONFIGURACION.read_text(encoding="utf-8-sig"))
    argumentos = sys.argv[1:]
    if argumentos == ["--version"]:
        print(configuracion["version"])
        return 0

    fuente = configuracion.get("actualizaciones")
    datos = carpeta_datos()
    if argumentos in ([BUSCAR], [COMPROBAR]):
        estado = _descargar_actualizacion(fuente, datos)
        return estado if argumentos == [COMPROBAR] else int(estado == EstadoActualizacion.ERROR)

    from firma_app import main

    if not fuente or "--help" in argumentos or "-h" in argumentos:
        return main(version=configuracion["version"])
    with instancia(datos) as disponible:
        if not disponible:
            ctypes.windll.user32.MessageBoxW(None, "eSign ya está abierto.", "eSign", 0x40)
            return 0
        busqueda = None
        try:
            gestor = _gestor(fuente)
            if gestor is not None:
                pendiente = gestor.get_update_pending_restart()
                if pendiente is not None:
                    gestor.apply_updates_and_restart_with_args(pendiente, argumentos)
                    return 0
                busqueda = BusquedaActualizaciones()
                busqueda.iniciar()
        except Exception:
            # Una caída del canal no impide iniciar el firmador.
            pass
        return main(version=configuracion["version"], comprobar_actualizaciones=busqueda.comprobar if busqueda else None)


if __name__ == "__main__":
    sys.exit(iniciar())
