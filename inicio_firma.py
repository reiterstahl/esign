"""Entrada del ejecutable y ciclo de actualización de la instalación Windows."""

import ctypes
import json
import logging
import msvcrt
import subprocess
import sys
from contextlib import contextmanager
from pathlib import Path

import velopack


CONFIGURACION = Path(__file__).with_name("distribucion.json")
BUSCAR = "--buscar-actualizaciones"


@contextmanager
def instancia(carpeta):
    """Protege las firmas en curso de los reinicios iniciados por otra ventana."""
    carpeta.mkdir(parents=True, exist_ok=True)
    with (carpeta / "instancia.lock").open("a+b") as archivo:
        archivo.seek(0)
        try:
            msvcrt.locking(archivo.fileno(), msvcrt.LK_NBLCK, 1)
        except OSError:
            yield False
        else:
            yield True


def _gestor(fuente):
    if fuente:
        gestor = velopack.UpdateManager(fuente)
        if gestor.get_current_version() and not gestor.get_is_portable():
            return gestor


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
    if argumentos == [BUSCAR]:
        try:
            gestor = _gestor(fuente)
            if gestor is not None:
                disponible = gestor.check_for_updates()
                if disponible is not None:
                    gestor.download_updates(disponible)
            return 0
        except Exception as error:
            datos.mkdir(parents=True, exist_ok=True)
            logging.basicConfig(filename=datos / "actualizaciones.log", level=logging.WARNING,
                                format="%(asctime)s %(message)s", encoding="utf-8")
            logging.warning("No se pudo descargar una actualización (%s).", type(error).__name__)
            return 1

    from firma_app import main

    if not fuente or "--help" in argumentos or "-h" in argumentos:
        return main()
    with instancia(datos) as disponible:
        if not disponible:
            ctypes.windll.user32.MessageBoxW(None, "eSign ya está abierto.", "eSign", 0x40)
            return 0
        try:
            gestor = _gestor(fuente)
            if gestor is not None:
                pendiente = gestor.get_update_pending_restart()
                if pendiente is not None:
                    gestor.apply_updates_and_restart_with_args(pendiente, argumentos)
                    return 0
                subprocess.Popen([sys.executable, BUSCAR], creationflags=subprocess.CREATE_NO_WINDOW)
        except Exception:
            # Una caída del canal no impide iniciar el firmador.
            pass
        return main()


if __name__ == "__main__":
    sys.exit(iniciar())
