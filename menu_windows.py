"""Entradas del Explorador de Windows: «Firmar con eSign» en los PDF y eSign en «Abrir con».

Se registran solo para el usuario (HKCU), sin permisos de administrador, y no cambian el programa
predeterminado de los PDF.
"""

import sys
from pathlib import Path

CLASES = r"Software\Classes"
VERBO = r"SystemFileAssociations\.pdf\shell\eSign.Firmar"
PROGID = "eSign.PDF"
APLICACION = r"Applications\eSign.exe"
ABRIR_CON = r".pdf\OpenWithProgids"
TEXTO = "Firmar con eSign"

# Con «Player», Windows muestra el verbo hasta con 100 PDF seleccionados (con «Document» el tope es 15).
# Igual lanza un proceso por archivo: los que llegan con eSign abierto pasan el PDF a esa ventana.
SELECCION = "Player"


def instalacion_velopack(ejecutable=None):
    """Ruta de eSign.exe si corre desde una instalación de Velopack, o None (código fuente o ZIP portátil)."""
    ejecutable = Path(ejecutable or sys.executable)
    carpeta = ejecutable.parent
    if carpeta.name.lower() == "current" and (carpeta.parent / "Update.exe").is_file():
        return ejecutable
    return None


def _valores(ejecutable):
    comando = f'"{ejecutable}" "%1"'
    return {
        VERBO: {"": TEXTO, "Icon": f'"{ejecutable}",0', "MultiSelectModel": SELECCION},
        VERBO + r"\command": {"": comando},
        PROGID: {"": "Documento PDF"},
        PROGID + r"\shell\open\command": {"": comando},
        APLICACION: {"FriendlyAppName": "eSign"},
        APLICACION + r"\SupportedTypes": {".pdf": ""},
        APLICACION + r"\shell\open\command": {"": comando},
    }


def registrado(ejecutable, base=CLASES):
    import winreg

    try:
        for ruta, valores in _valores(ejecutable).items():
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, f"{base}\\{ruta}") as clave:
                for nombre, valor in valores.items():
                    if winreg.QueryValueEx(clave, nombre)[0] != valor:
                        return False
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, f"{base}\\{ABRIR_CON}") as clave:
            winreg.QueryValueEx(clave, PROGID)
    except OSError:
        return False
    return True


def registrar(ejecutable, base=CLASES):
    import winreg

    for ruta, valores in _valores(ejecutable).items():
        with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, f"{base}\\{ruta}", 0, winreg.KEY_SET_VALUE) as clave:
            for nombre, valor in valores.items():
                winreg.SetValueEx(clave, nombre, 0, winreg.REG_SZ, valor)
    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, f"{base}\\{ABRIR_CON}", 0, winreg.KEY_SET_VALUE) as clave:
        winreg.SetValueEx(clave, PROGID, 0, winreg.REG_NONE, b"")
    _avisar_al_explorador()


def asegurar(ejecutable, base=CLASES):
    """Registra las entradas si faltan o apuntan a otra ruta. Devuelve True si tuvo que escribirlas."""
    if registrado(ejecutable, base):
        return False
    registrar(ejecutable, base)
    return True


def eliminar(base=CLASES):
    import winreg

    for ruta in (VERBO, PROGID, APLICACION):
        _borrar_arbol(winreg.HKEY_CURRENT_USER, f"{base}\\{ruta}")
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, f"{base}\\{ABRIR_CON}", 0, winreg.KEY_SET_VALUE) as clave:
            winreg.DeleteValue(clave, PROGID)
    except FileNotFoundError:
        pass
    _avisar_al_explorador()


def _borrar_arbol(raiz, ruta):
    import winreg

    try:
        with winreg.OpenKey(raiz, ruta, 0, winreg.KEY_READ) as clave:
            hijas = []
            while True:
                try:
                    hijas.append(winreg.EnumKey(clave, len(hijas)))
                except OSError:
                    break
    except FileNotFoundError:
        return
    for hija in hijas:
        _borrar_arbol(raiz, f"{ruta}\\{hija}")
    winreg.DeleteKey(raiz, ruta)


def _avisar_al_explorador():
    import ctypes

    SHCNE_ASSOCCHANGED = 0x08000000
    ctypes.windll.shell32.SHChangeNotify(SHCNE_ASSOCCHANGED, 0, None, None)
