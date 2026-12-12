"""Diferencias entre sistemas operativos. El resto de eSign no pregunta en qué sistema corre."""

from contextlib import contextmanager
import errno
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import webbrowser


ES_WINDOWS = sys.platform == "win32"
ES_MACOS = sys.platform == "darwin"
SISTEMA = "windows" if ES_WINDOWS else "macos" if ES_MACOS else "otro"

# La comprobación de firmas de Office usa .NET, que solo existe en Windows.
OFFICE_DISPONIBLE = ES_WINDOWS

# Evita que los procesos auxiliares abran una consola en Windows.
SIN_CONSOLA = subprocess.CREATE_NO_WINDOW if ES_WINDOWS else 0


# Errores de Windows en unidades sin flujos alternativos de datos, como FAT, exFAT o algunas carpetas de red.
SIN_FLUJOS_ALTERNATIVOS = {1, 50, 87, 123}


def leer_zona_windows(ruta):
    """Marca de procedencia (Zone.Identifier) del archivo, si Windows la tiene."""
    if not ES_WINDOWS:
        return None
    try:
        return Path(f"{ruta}:Zone.Identifier").read_bytes()
    except OSError as error:
        if isinstance(error, FileNotFoundError) or getattr(error, "winerror", None) in SIN_FLUJOS_ALTERNATIVOS:
            return None
        raise


def conservar_zona_windows(ruta, zona):
    """Copia la marca de procedencia. Se omite donde la unidad no la admite, como hace Windows al copiar ahí."""
    if zona is None:
        return
    try:
        Path(f"{ruta}:Zone.Identifier").write_bytes(zona)
    except OSError as error:
        # La copia firmada vale más que la marca: no se pierde una firma por guardarla en una memoria USB.
        if getattr(error, "winerror", None) not in SIN_FLUJOS_ALTERNATIVOS:
            raise


def carpeta_datos():
    """Carpeta de eSign en la cuenta: identidad, preferencias y copias para GAUDI."""
    if ES_WINDOWS:
        base = os.environ.get("LOCALAPPDATA") or Path.home() / "AppData" / "Local"
    elif ES_MACOS:
        base = Path.home() / "Library" / "Application Support"
    else:
        # Fuera de Windows y macOS solo sirve para desarrollar y probar.
        base = os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share"
    return Path(base) / "eSign"


def carpeta_gaudi():
    """Carpeta de las copias para GAUDI.

    En macOS tiene que ser visible: el Agente GAUDI recibe la copia arrastrada desde el Finder y su diálogo para guardar
    no muestra ~/Library. Se evitan Documentos, Escritorio y Descargas, que macOS protege con permisos aparte.
    """
    if ES_MACOS:
        return Path.home() / "eSign" / "GAUDI"
    return carpeta_datos() / "GAUDI"


def abrir_aplicacion(identificador):
    """Abre una aplicación de macOS por su identificador de paquete. Entrega False si no está instalada."""
    if not ES_MACOS:
        return False
    try:
        return subprocess.run(["/usr/bin/open", "-b", identificador], capture_output=True, timeout=15).returncode == 0
    except (OSError, subprocess.TimeoutExpired):
        return False


def controladores_pkcs11():
    """Rutas donde los instaladores oficiales dejan el controlador de la tarjeta, en orden de preferencia."""
    if ES_WINDOWS:
        return (
            Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Smart Card Middleware" / "bin" / "idoPKCS.dll",
            Path(os.environ.get("WINDIR", r"C:\Windows")) / "System32" / "aetpkss1.dll",
        )
    if ES_MACOS:
        # Idopte, del instalador «Usuarios MAC», y el controlador anterior de Athena (docs/macos-reconocimiento.md).
        return (Path("/Library/SCMiddleware/libidop11.dylib"), Path("/usr/local/lib/libASEP11.dylib"))
    return (Path("/usr/lib/SCMiddleware/libidop11.so"),)


def _open(argumentos, mensaje):
    """Ejecuta /usr/bin/open, que entrega la tarea al sistema y termina enseguida."""
    try:
        resultado = subprocess.run(["/usr/bin/open", *argumentos], capture_output=True, timeout=15)
    except subprocess.TimeoutExpired as error:
        raise OSError(mensaje) from error
    if resultado.returncode:
        raise OSError(mensaje)


def abrir_archivo(ruta):
    """Abre el archivo con la aplicación predeterminada del sistema."""
    if ES_WINDOWS:
        os.startfile(ruta)
    elif ES_MACOS:
        _open(["--", str(ruta)], "macOS no pudo abrir el archivo.")
    else:
        webbrowser.open(Path(ruta).as_uri())


def mostrar_en_carpeta(ruta):
    """Abre la carpeta del archivo con el archivo seleccionado."""
    if ES_WINDOWS:
        explorador = Path(os.environ.get("WINDIR", r"C:\Windows")) / "explorer.exe"
        subprocess.Popen(f'"{explorador}" /select,"{ruta}"')
    elif ES_MACOS:
        _open(["-R", "--", str(ruta)], "El Finder no pudo mostrar el archivo.")
    else:
        webbrowser.open(Path(ruta).parent.as_uri())


def publicar_sin_reemplazar(temporal, destino):
    """Mueve el archivo terminado a su destino y falla si ya existe algo con ese nombre."""
    if ES_WINDOWS:
        # En Windows, rename nunca reemplaza un archivo existente.
        temporal.rename(destino)
        return
    try:
        # Un enlace duro publica el archivo completo de una vez y no reemplaza nada.
        os.link(temporal, destino)
    except OSError as error:
        # Las unidades FAT y exFAT, comunes en memorias USB, no admiten enlaces duros.
        if error.errno not in (errno.EPERM, errno.ENOTSUP, errno.EOPNOTSUPP, errno.EMLINK):
            raise
        with temporal.open("rb") as origen, destino.open("xb") as salida:
            try:
                shutil.copyfileobj(origen, salida)
                salida.flush()
                os.fsync(salida.fileno())
            except BaseException:
                salida.close()
                destino.unlink(missing_ok=True)
                raise


@contextmanager
def instancia(carpeta, nombre="instancia.lock"):
    """Cerrojo compartido entre procesos. Entrega False si otro proceso ya lo tiene."""
    carpeta.mkdir(parents=True, exist_ok=True)
    with (carpeta / nombre).open("a+b") as archivo:
        archivo.seek(0)
        try:
            if ES_WINDOWS:
                import msvcrt
                msvcrt.locking(archivo.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(archivo.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            yield False
        else:
            yield True


def avisar(mensaje, titulo="eSign"):
    """Muestra un aviso nativo cuando todavía no hay ventana de eSign."""
    if ES_WINDOWS:
        import ctypes
        ctypes.windll.user32.MessageBoxW(None, mensaje, titulo, 0x40)
    elif ES_MACOS:
        # Los textos van como argumentos y no dentro del script, para no interpretarlos.
        subprocess.run(["/usr/bin/osascript", "-e", "on run argv", "-e",
                        "display alert (item 1 of argv) message (item 2 of argv)", "-e", "end run",
                        titulo, mensaje], check=False)
    else:
        print(mensaje, file=sys.stderr)


def guardar_json(ruta, valores):
    """Escribe un JSON completo o no lo escribe: nunca deja un archivo a medias."""
    ruta.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=ruta.parent, prefix=".perfil-") as carpeta:
        temporal = Path(carpeta) / ruta.name
        temporal.write_text(json.dumps(valores, ensure_ascii=False), encoding="utf-8")
        temporal.replace(ruta)


def permitir_primer_plano():
    """Deja que la ventana ya abierta pase al frente cuando este proceso le entrega un PDF."""
    if ES_WINDOWS:
        import ctypes
        ASFW_ANY = -1
        ctypes.windll.user32.AllowSetForegroundWindow(ASFW_ANY)


def traer_al_frente():
    """Restaura y activa la ventana principal de este proceso (Windows)."""
    if not ES_WINDOWS:
        return
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.WinDLL("user32", use_last_error=True)
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    user32.IsWindowVisible.argtypes = [wintypes.HWND]
    user32.GetWindow.argtypes = [wintypes.HWND, wintypes.UINT]
    user32.GetWindow.restype = wintypes.HWND
    user32.IsIconic.argtypes = [wintypes.HWND]
    user32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
    user32.SetForegroundWindow.argtypes = [wintypes.HWND]
    GW_OWNER, SW_RESTORE = 4, 9
    ventanas = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def revisar(ventana, _):
        proceso = wintypes.DWORD()
        user32.GetWindowThreadProcessId(ventana, ctypes.byref(proceso))
        if proceso.value == os.getpid() and user32.IsWindowVisible(ventana) and not user32.GetWindow(ventana, GW_OWNER):
            ventanas.append(ventana)
            return False
        return True

    user32.EnumWindows(revisar, 0)
    for ventana in ventanas:
        if user32.IsIconic(ventana):
            user32.ShowWindow(ventana, SW_RESTORE)
        user32.SetForegroundWindow(ventana)


def preparar_proceso():
    """Ajustes del proceso antes de crear la ventana."""
    if ES_MACOS:
        try:
            from Foundation import NSBundle
        except ImportError:
            return
        # Desde el código, macOS mostraría «Python» en el menú de la aplicación.
        informacion = NSBundle.mainBundle().infoDictionary()
        if informacion is not None and informacion.get("CFBundleName") in (None, "Python"):
            informacion["CFBundleName"] = "eSign"


def icono_ventana():
    """Icono de la ventana. En macOS lo pone el paquete de la aplicación."""
    icono = Path(__file__).with_name("windows") / "firma.ico"
    return str(icono) if ES_WINDOWS and icono.is_file() else None
