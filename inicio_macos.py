"""Entrada de eSign.app en macOS."""

import json
import sys
from pathlib import Path

from plataforma import avisar, carpeta_datos, instancia


def comprobador_de_versiones(version, fuente=None):
    """Busca un release más nuevo para Acerca de. En macOS no se descarga nada por cuenta propia."""
    def comprobar(_descargar=False):
        from actualizaciones import RELEASES_GITHUB, version_nueva_macos

        try:
            return "disponible" if version_nueva_macos(version, fuente or RELEASES_GITHUB) else "al_dia"
        except Exception:
            return "error"

    return comprobar


CONFIGURACION = Path(__file__).with_name("distribucion.json")


def iniciar():
    configuracion = json.loads(CONFIGURACION.read_text(encoding="utf-8")) if CONFIGURACION.is_file() else {}
    version = configuracion.get("version")
    argumentos = sys.argv[1:]
    if argumentos == ["--version"]:
        print(version)
        return 0

    from firma_app import main

    if "--help" in argumentos or "-h" in argumentos:
        return main(version=version)
    with instancia(carpeta_datos()) as disponible:
        if not disponible:
            avisar("eSign ya está abierto.")
            return 0
        return main(version=version, comprobar_actualizaciones=version and comprobador_de_versiones(version))


if __name__ == "__main__":
    sys.exit(iniciar())
